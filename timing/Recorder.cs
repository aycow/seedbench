using System;
using System.IO;
using System.Collections.Generic;
using System.Diagnostics;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging.Profiling;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.CPU;
using Antmicro.Renode.Peripherals.DMA;
using Antmicro.Renode.Peripherals.Sound;

namespace Antmicro.Renode.Peripherals
{
    // Installed only in the dedicated capture machine. Never changes CPU grants.
    public static class TimingCommands
    {
        public static void StartTiming(this CortexM cpu, H7Sai sai, H7StreamDma dma,
            Miscellaneous.STM32_DMAMUX mux, string path, ulong callback, ulong instructions,
            uint callbacks, uint limit, uint mode, ulong from, ulong to)
        {
            capture = new Recorder(cpu, sai, dma, mux, path, callback, instructions,
                callbacks, limit, mode, from, to);
        }
        public static void FinishTiming(this CortexM cpu) { capture.Close(); }
        private static Recorder capture;
    }

    internal sealed class Recorder
    {
        readonly CortexM cpu;
        readonly H7Sai sai;
        readonly H7StreamDma dma;
        readonly IBusController bus;
        readonly BinaryWriter file;
        readonly Stopwatch timer = new Stopwatch();
        readonly HashSet<ulong> decoded = new HashSet<ulong>();
        readonly ulong callback, instructions, from, to;
        readonly uint limit, callbacks, mode;
        uint returns, returnPc, dropped, reason;
        ulong total, all;
        bool pending, recording, selected;
        ulong Now => cpu.TimeHandle.TotalElapsedTime.TotalNanoseconds;

        public Recorder(CortexM cpu, H7Sai sai, H7StreamDma dma, Miscellaneous.STM32_DMAMUX mux,
            string path, ulong callback, ulong instructions, uint callbacks, uint limit,
            uint mode, ulong from, ulong to)
        {
            this.cpu=cpu; this.sai=sai; this.dma=dma; this.callback=callback;
            this.instructions=instructions; this.callbacks=callbacks; this.limit=limit;
            this.mode=mode; this.from=from; this.to=to;
            bus = cpu.GetMachine().SystemBus;
            file = new BinaryWriter(new BufferedStream(File.Create(path),65536));
            State(40);
            if(mode!=0)
            {
                cpu.AddHookAtInterruptBegin(_ => pending=true);
                cpu.AddHookAtInterruptEnd(_ => Event(6,0,0,0,Now));
                cpu.SetHookAtBlockBegin(Begin);
                cpu.SetHookAtBlockEnd(End);
                if(mode==3 || mode==4 || mode==6) cpu.SetHookAtMemoryAccess(Access);
                for(int i=0;i<8;i++)
                {
                    int id=i;
                    ((IGPIOWithHooks)dma.Connections[i]).AddStateChangedHook(level =>
                        Event(9,(uint)id,level?1u:0u,dma.Transfers(id),Now));
                    if(mode==5 || mode==6)
                        ((IGPIOWithHooks)mux.Connections[i]).AddStateChangedHook(level =>
                        {
                            if(level) Event(10,(uint)id,dma.Transfers(id),dma.ReadDoubleWord(20+24*id),Now);
                        });
                }
                if(mode==5 || mode==6)
                {
                    ((IGPIOWithHooks)sai.TxRequest).AddStateChangedHook(v=>{if(v) Event(11,0,0,0,Now);});
                    ((IGPIOWithHooks)sai.RxRequest).AddStateChangedHook(v=>{if(v) Event(11,1,0,0,Now);});
                }
                recording=true;
            }
            timer.Start();
        }

        void Write(uint tag,uint a,uint b,uint c,ulong d)
        {
            file.Write(tag); file.Write(a); file.Write(b); file.Write(c); file.Write(d);
        }
        void Event(uint tag,uint a,uint b,uint c,ulong d)
        {
            if(!recording) return;
            if(file.BaseStream.Position+8192>=limit) { dropped++; Stop(3); return; }
            Write(tag,a,b,c,d);
        }
        void Stop(uint why)
        {
            recording=false; reason=why;
            Write(30,why,returns,dropped,total);
            Write(31,(uint)cpu.PC,0,0,Now);
        }
        void Begin(ulong pc,uint bytes)
        {
            if(!recording) return;
            if(pending)
            {
                Event(5,(uint)cpu.GetRegister((int)CortexMRegisters.CPSR)&511,(uint)pc,(uint)cpu.SP,Now);
                pending=false;
            }
            if(returnPc!=0 && pc==returnPc)
            {
                Event(8,(uint)pc,0,0,Now); returnPc=0;
                if(++returns==callbacks) {Stop(2);return;}
            }
            // A back-edge may target the first instruction of a running callback.
            if(pc==callback && callback!=0 && returnPc==0)
            {
                returnPc=(uint)cpu.LR & ~1u;
                Event(7,(uint)pc,returnPc,(uint)cpu.GetRegister(2),Now);
            }
            selected=pc>=from && pc<to;
        }

        void End(ulong pc,uint count)
        {
            all+=count;
            if(!recording || count==0) return;
            total+=count;
            if(selected && mode!=1 && mode!=5)
            {
                // First encounter of each actual executed prefix. Never read MMIO as code.
                if(decoded.Add((pc<<32)|count))
                {
                    ulong ip=pc;
                    for(uint j=0;j<count;j++)
                    {
                        if(!(ip<0x10000 || ip>=0x08000000 && ip<0x08020000 ||
                            ip>=0x24000000 && ip<0x24080000 || ip>=0x90000000 && ip<0x90800000))
                        { Event(13,(uint)ip,0,0,0); break; }
                        uint op=bus.ReadWord(ip,cpu);
                        uint n=(op>>11)>=29?4u:2u;
                        if(n==4) op|=(uint)bus.ReadWord(ip+2,cpu)<<16;
                        Event(12,(uint)ip,n,op,0);
                        ip+=n;
                    }
                }
                Event(1,(uint)pc,count,0,0);
            }
            else if(mode!=1 && mode!=5) Event(2,0,count,0,0);
            if(recording && total>=instructions) Stop(1);
            if(recording && file.BaseStream.Position+65536>=limit) Stop(3);
        }
        void Access(ulong pc,MemoryOperation op,ulong address,ulong physical,uint width,ulong value)
        {
            if(!recording || !selected || op==MemoryOperation.InsnFetch) return;
            Event(20+(uint)op,(uint)pc,(uint)physical,width,address==physical?value:ulong.MaxValue);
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
        public void Close()
        {
            timer.Stop();
            if(recording || mode==0) Stop(0);
            State(50);
            Write(61,0,0,0,all);
            Write(60,(uint)(Process.GetCurrentProcess().PeakWorkingSet64/1024),0,0,(ulong)timer.Elapsed.Ticks);
            file.Dispose();
        }
    }
}


