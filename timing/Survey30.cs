using System;
using System.IO;
using System.Diagnostics;
using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging.Profiling;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.CPU;
using Antmicro.Renode.Peripherals.DMA;
using Antmicro.Renode.Peripherals.Sound;

namespace Antmicro.Renode.Peripherals
{
    // One fresh CLI machine for each pass. No writes to any guest register or memory.
    public static class SurveyCommands30
    {
        static Survey30 active;
        public static void SurveyStart(this CortexM cpu, H7Sai sai, H7StreamDma dma,
            string path, uint target, uint max, uint budget, uint level)
        {
            active = new Survey30(cpu, sai, dma, path, target, max, budget, level);
        }
        public static void SurveyEnd(this CortexM cpu) { active.Close(); active = null; }
    }

    internal sealed class Survey30
    {
        readonly CortexM cpu;
        readonly H7Sai sai;
        readonly H7StreamDma dma;
        readonly IBusController bus;
        readonly BinaryWriter file, rows;
        readonly Stopwatch timer = new Stopwatch();
        readonly uint max, level;
        readonly bool discover, unconfigured;
        uint callback, dispatch, lastBlx;
        readonly HashSet<uint> selected = new HashSet<uint>();
        readonly HashSet<uint> sites = new HashSet<uint>();
        readonly HashSet<ulong> checkedBlocks = new HashSet<ulong>();
        readonly HashSet<uint> codes = new HashSet<uint>();
        readonly string folder;
        BinaryWriter trace, predicates;
        long remaining;
        ulong total, path, entered;
        uint index, returnPc, sp, vector, arg, input, output, n, nblocks, nested, proof;
        uint rx, rate, first, second;
        bool pending;
        ulong Now => cpu.TimeHandle.TotalElapsedTime.TotalNanoseconds;
        uint Flags => (uint)cpu.GetRegister((int)CortexMRegisters.CPSR);
        static BinaryWriter Open(string path)
        {
            return new BinaryWriter(new BufferedStream(File.Create(path),65536));
        }
        public Survey30(CortexM cpu, H7Sai sai, H7StreamDma dma, string path, uint target,
            uint max, uint budget, uint level)
        {
            this.cpu=cpu; this.sai=sai; this.dma=dma; this.callback=target;
            this.max=max; this.level=level; remaining=budget;
            bus=cpu.GetMachine().SystemBus;
            folder=Path.GetDirectoryName(path);
            rows=Open(path);
            file=Open(Path.Combine(folder,"status"));
            foreach(var line in File.ReadLines(Path.Combine(folder,"selection"))) selected.Add(uint.Parse(line));
            discover=callback==0;
            unconfigured=sai.SlotRate==0;
            State(40);
            if(level!=0)
            {
                cpu.AddHookAtInterruptBegin(_ => { pending=true; lastBlx=0; });
                cpu.AddHookAtInterruptEnd(_ => { lastBlx=0; if(trace!=null) Event(6,0,0,0,Now); });
                cpu.SetHookAtBlockBegin(Begin);
                cpu.SetHookAtBlockEnd(End);
                if(selected.Count!=0)
                {
                    cpu.SetHookAtMemoryAccess(Access);
                    foreach(var line in File.ReadLines(Path.Combine(folder,"sites")))
                        probes.Add(uint.Parse(line));
                    ArmNext();
                }
            }
            timer.Start();
        }

        readonly List<uint> probes=new List<uint>();
        bool armed;
        // Install before the target's first translated block. Installing in
        // Begin on the entry PC can miss IT in that already-translated block.
        // Intervening driver instructions are never saved as callback data.
        void ArmNext()
        {
            bool next=selected.Contains(index);
            if(next==armed) return;
            foreach(var site in probes)
            {
                if(next) cpu.AddHook(site,Probe);
                else cpu.RemoveHook(site,Probe);
            }
            armed=next;
        }
        void Probe(ICpuSupportingGdb source, ulong addr)
        {
            if(predicates==null) return;
            if(predicates.BaseStream.Position>=1048576) throw new InvalidDataException("Predicate budget");
            predicates.Write((uint)addr);
            predicates.Write(Flags);
        }

        static bool Ram(uint a,uint bytes)
        {
            ulong end=(ulong)a+bytes;
            return (a&3)==0 && (a>=0x20000000 && end<=0x20020000 ||
                a>=0x24000000 && end<=0x24080000 || a>=0x30000000 && end<=0x30048000 ||
                a>=0x38000000 && end<=0x38010000 || a>=0xc0000000 && end<=0xc4000000);
        }
        static uint Mix(uint h, uint word) { return unchecked((h^word)*16777619u); }
        uint Fingerprint(uint a, uint b, uint bytes)
        {
            if(!Ram(a,bytes) || b!=0 && !Ram(b,bytes)) throw new InvalidDataException("Audio pointer outside RAM");
            uint hash=2166136261;
            foreach(var value in bus.ReadBytes(a,(int)bytes)) hash=Mix(hash,value);
            if(b!=0) foreach(var value in bus.ReadBytes(b,(int)bytes)) hash=Mix(hash,value);
            return hash;
        }
        // A stripped target must be reached directly through BLX in the audio
        // DMA handler, with two stack buffers and the observed frame count.
        bool IsDispatch()
        {
            uint len=dma.ConfiguredLength(1), frames=(uint)cpu.GetRegister(2);
            if((uint)cpu.LR!=(lastBlx|1u) || (Flags&511)!=28 || sai.SlotRate==0 ||
                len==0 || len%4!=0 || frames!=len/4 && frames!=len/2) return false;
            uint a=(uint)cpu.GetRegister(0), b=(uint)cpu.GetRegister(1);
            uint bytes=frames==len/2?frames*4:8;
            return a!=b && Ram(a,bytes) && Ram(b,bytes) &&
                unchecked(a-(uint)cpu.SP)<32768 && unchecked(b-(uint)cpu.SP)<32768;
        }
        readonly Dictionary<ulong,uint> calls = new Dictionary<ulong,uint>();
        uint BlxReturn(ulong pc,uint count)
        {
            ulong key=(pc<<32)|count;
            uint result;
            if(calls.TryGetValue(key,out result)) return result;
            for(uint j=0;j<count;j++)
            {
                if(!Code(pc)) return 0;
                uint op=bus.ReadWord(pc,cpu);
                pc+=op>=0xe800?4u:2u;
                if(j+1==count && (op&0xff87)==0x4780) result=(uint)pc;
            }
            if(calls.Count>=65536) throw new InvalidDataException("Dispatch search exhausted");
            calls.Add(key,result);
            return result;
        }
        void Begin(ulong pc,uint size)
        {
            if(index>=max) return;
            if(pending)
            {
                if(returnPc!=0) nested++;
                if(trace!=null) Event(5,Flags&511,(uint)pc,(uint)cpu.SP,Now);
                pending=false;
            }
            if(returnPc!=0)
            {
                if(pc!=returnPc || (uint)cpu.SP!=sp || (Flags&511)!=vector) return;
                if(trace!=null)
                {
                    Event(8,(uint)pc,0,0,Now);
                    trace.Dispose(); predicates.Dispose(); trace=null; predicates=null;
                }
                if(n==0 || nested>65535) throw new InvalidDataException("Invalid return");
                if(level>=3) output=Fingerprint(first,second,4*arg);
                rows.Write(index++); rows.Write(n); rows.Write(nblocks); rows.Write(path);
                rows.Write((ushort)nested); rows.Write((ushort)vector);
                rows.Write(arg); rows.Write(input); rows.Write(output);
                rows.Write(proof); rows.Write(rx); rows.Write(rate);
                rows.Write(entered); rows.Write(total);
                returnPc=0;
                if(probes.Count!=0) ArmNext();
            }
            if(index>=max) return;
            if(discover)
            {
                if(lastBlx==0 || !IsDispatch()) return;
                if(callback!=0 && (pc!=callback || dispatch!=lastBlx))
                    throw new InvalidDataException("Ambiguous indirect callback");
                callback=(uint)pc;
                dispatch=lastBlx;
            }
            if(pc!=callback) return;
            returnPc=(uint)cpu.LR&~1u;
            sp=(uint)cpu.SP; vector=Flags&511;
            n=nblocks=nested=0; path=0; proof=0;
            arg=(uint)cpu.GetRegister(2);
            entered=total;
            if(returnPc==0 || arg==0 || arg>4096) throw new InvalidDataException("Callback ABI");
            rate=sai.SlotRate;
            rx=dma.Transfers(1);
            // For startup surveys the pre-boot snapshot does not describe
            // the first audio callback's clock tree.
            if(index==0 && unconfigured && rate!=0) State(70);
            if(level>=3)
            {
                uint a=(uint)cpu.GetRegister(0), b=(uint)cpu.GetRegister(1);
                if(!Ram(a,8) || !Ram(b,8)) throw new InvalidDataException("Callback pointer");
                proof=Mix(Mix(Mix(Mix(Flags,a),b),returnPc),sp);
                first=b; second=0;
                if(rate!=0 && arg*2==dma.ConfiguredLength(1)) input=Fingerprint(a,0,4*arg);
                else
                {
                    first=bus.ReadDoubleWord(b,cpu); second=bus.ReadDoubleWord(b+4,cpu);
                    uint left=bus.ReadDoubleWord(a,cpu), right=bus.ReadDoubleWord(a+4,cpu);
                    if(second==0 || right==0) throw new InvalidDataException("Missing stereo channel");
                    input=Fingerprint(left,right,4*arg);
                }
            }
            if(selected.Contains(index))
            {
                codes.Clear(); checkedBlocks.Clear();
                trace=Open(Path.Combine(folder,index+".events"));
                predicates=Open(Path.Combine(folder,index+".it"));
                Event(7,callback,returnPc,arg,Now);
            }
        }

        // Compose an instruction-stream fingerprint across block boundaries.
        // Splitting a block for an IT probe or time grant must not change the path.
        struct Prefix { public ulong scale,offset; public uint end; }
        readonly Dictionary<ulong,Prefix> prefixes=new Dictionary<ulong,Prefix>();
        static bool Code(ulong ip)
        {
            return ip<0x10000 || ip>=0x08000000 && ip<0x08020000 ||
                ip>=0x24000000 && ip<0x24080000 || ip>=0x90000000 && ip<0x90800000;
        }
        uint previous;
        void End(ulong pc,uint count)
        {
            total+=count;
            if(discover && index<max)
                lastBlx=returnPc==0 && count>0 && sai.SlotRate!=0 ? BlxReturn(pc,count) : 0;
            if(returnPc==0 || count==0) return;
            if(count>600000-n) throw new InvalidDataException("Callback exceeds 600000 slots");
            if(level>=2)
            {
                ulong key=(pc<<32)|count;
                Prefix p;
                bool cached=prefixes.TryGetValue(key,out p);
                if(trace!=null && checkedBlocks.Add(key) || !cached)
                {
                    p=new Prefix { scale=1 };
                    ulong ip=pc;
                    for(uint j=0;j<count;j++)
                    {
                        if(!Code(ip)) throw new InvalidDataException("Unsupported code mapping");
                        uint op=bus.ReadWord(ip,cpu);
                        if((op&0xff00)==0xbf00 && (op&15)!=0 && (op&0xf0)!=0xf0) sites.Add((uint)ip);
                        uint w=op>=0xe800?4u:2u;
                        if(w==4) {
                            if(!Code(ip+2)) throw new InvalidDataException("Code crossing");
                            op|=(uint)bus.ReadWord(ip+2,cpu)<<16;
                        }
                        p.scale=unchecked(p.scale*1099511628211UL);
                        p.offset=unchecked(p.offset*1099511628211UL+((ip<<32)|op));
                        if(trace!=null && codes.Add((uint)ip)) Event(12,(uint)ip,w,op,0);
                        ip+=w;
                    }
                    p.end=(uint)ip;
                    if(prefixes.Count>=65536) throw new InvalidDataException("Block budget");
                    prefixes[key]=p;
                }
                path=unchecked(path*p.scale+p.offset);
                if(n==0 || previous!=(uint)pc) nblocks++;
                previous=p.end;
            }
            n+=count;
            if(trace!=null) Event(1,(uint)pc,count,0,0);
        }
        void Access(ulong pc,MemoryOperation op,ulong address,ulong physical,uint width,ulong value)
        {
            if(trace==null || op==MemoryOperation.InsnFetch) return;
            if(address!=physical) throw new InvalidDataException("Address translation");
            Event(20+(uint)op,(uint)pc,(uint)physical,width,value);
        }
        void Event(uint tag,uint a,uint b,uint c,ulong d)
        {
            remaining-=24;
            if(remaining<0) throw new InvalidDataException("Detailed trace storage exhausted");
            trace.Write(tag); trace.Write(a); trace.Write(b); trace.Write(c); trace.Write(d);
        }
        void Write(uint tag,uint a,uint b,uint c,ulong d)
        {
            file.Write(tag); file.Write(a); file.Write(b); file.Write(c); file.Write(d);
        }
        public void Close()
        {
            timer.Stop();
            if(sites.Count>4096) throw new InvalidDataException("IT sites");
            File.WriteAllLines(Path.Combine(folder,"observed"),System.Linq.Enumerable.Select(sites,x=>x.ToString()));
            rows.Dispose();
            if(trace!=null) { trace.Dispose(); predicates.Dispose(); }
            State(50);
            Write(62,callback,dispatch,0,0);
            Write(61,index,returnPc,level,total);
            Write(60,(uint)(Process.GetCurrentProcess().PeakWorkingSet64/1024),0,0,(ulong)timer.Elapsed.Ticks);
            file.Dispose();
        }
        void State(uint tag)
        {
            Write(tag,(uint)cpu.PC,(uint)cpu.SP,sai.SlotRate,cpu.ExecutedInstructions);
            Write(tag+1,(uint)sai.Underruns,(uint)sai.Overruns,(uint)sai.Slots,Now);
            for(int i=0;i<8;i++) Write(tag+2,(uint)i,dma.Transfers(i),dma.ConfiguredLength(i),dma.TransferErrors(i));
            foreach(uint addr in new uint[]{0x58024400,0x58024410,0x58024418,0x5802441c,0x58024420,
                0x58024428,0x5802442c,0x58024430,0x58024434,0x58024438,0x5802443c,0x58024440,
                0x58024450,0x58024444,0x58024448,0x5802444c,0x52002000,0x52004140,0x52004148,0x52004154,
                0x52005000,0x52005014,0x40015804,0x4001580c,0x40015810,0x40015824,0x40020800,
                0x40020804,0xe000ed14,0xe000ed88,0xe000ed94,0xe000ef34,0xe000e408,0xe000e40c,
                0x58020014,0x58020414,0x58020814,0x58020c14,0x58021014,0x58021414,0x58021814})
                Write(tag+3,addr,bus.ReadDoubleWord(addr,cpu),0,0);
            for(int i=0;i<8;i++)
                for(int j=0;j<4;j++)
                    Write(tag+3,(uint)(0x40020010+24*i+4*j),dma.ReadDoubleWord(16+24*i+4*j),0,0);
        }

    }
}
