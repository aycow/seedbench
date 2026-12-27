using System;
using System.Collections.Generic;
using System.IO;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging.Profiling;
using Antmicro.Renode.Peripherals.CPU;

namespace Antmicro.Renode.Peripherals
{
    // One monitor session per fresh CLI machine. Never write CPU or guest state.
    public static class ProfileCommands
    {
        public static void BeginObservation(this CortexM cpu, bool memory, string symbols, ulong callback)
        {
            sessions.Add(cpu, new Observer(cpu, memory, symbols, callback));
        }

        public static void BeginStreamObservation(this CortexM cpu, string symbols, ulong callback)
        {
            sessions.Add(cpu, new Observer(cpu, true, symbols, callback, true));
        }

        public static void SaveObservation(this CortexM cpu, string path)
        {
            sessions[cpu].Save(path);
            sessions.Remove(cpu);
        }

        public static void WatchAudio(this CortexM cpu, Sound.H7Sai sai, DMA.H7StreamDma dma,
            Miscellaneous.STM32_DMAMUX mux)
        {
            var observer = sessions[cpu];
            observer.Watch(0, sai.TxRequest);
            observer.Watch(1, sai.RxRequest);
            observer.Watch(2, sai.IRQ, true);
            for(int i = 0; i < 8; i++)
            {
                observer.Watch(10 + i, mux.Connections[i]);
                observer.Watch(20 + i, dma.Connections[i], true);
            }
        }

        private static readonly Dictionary<CortexM, Observer> sessions = new Dictionary<CortexM, Observer>();
    }

    internal sealed class Observer
    {
        public Observer(CortexM cpu, bool memory, string symbols, ulong callback, bool bounded = false)
        {
            this.cpu = cpu;
            this.bounded = bounded;
            this.callback = callback;
            foreach(var entry in File.ReadLines(symbols)) functions.Add(ulong.Parse(entry));
            // A preempted BL does not call the exception vector.
            cpu.AddHookAtInterruptBegin(_ => { previousCount = 0; pendingInterrupt = true; });
            cpu.AddHookAtInterruptEnd(_ =>
            {
                previousCount = 0;
                if(KeepEvent()) events.Add($"interrupt {total} {Now} 0 0");
            });
            cpu.SetHookAtBlockBegin(Begin);
            cpu.SetHookAtBlockEnd(Block);
            traceMemory = memory;
            if(memory) cpu.SetHookAtMemoryAccess(Access);
        }

        public void Save(string path)
        {
            using(var writer = new StreamWriter(path))
            {
                writer.WriteLine($"cpu {cpu.ExecutedInstructions} {total} {Now}");
                foreach(var block in blocks)
                    writer.WriteLine($"block {block.Key} {block.Value.Visits} {block.Value.Instructions}");
                if(omittedBlocks != 0)
                    writer.WriteLine($"block {ulong.MaxValue} {unattributed.Visits} {unattributed.Instructions}");
                foreach(var edge in edges)
                    writer.WriteLine($"edge {edge.Key.Item1} {edge.Key.Item2} {edge.Key.Item3} {edge.Value}");
                foreach(var line in signals)
                    writer.WriteLine($"signal {line.Key} {line.Value.Count} {line.Value.First} {line.Value.Last}");
                foreach(var entry in events) writer.WriteLine(entry);
                if(bounded)
                {
                    long chars = 0;
                    foreach(var entry in events) chars += entry.Length;
                    writer.WriteLine($"coverage {events.Count} {dropped} {chars} {omittedBlocks} {omittedEdges} {omittedTouches}");
                }
                writer.WriteLine($"stack {minimum} {deepest} {samples}");
                if(traceMemory)
                {
                    writer.WriteLine($"sdram {reads} {writes} {readBytes} {writeBytes} {contiguous} {sameLine} {spans} {crossings} {controllerDrops} {early}");
                    foreach(var entry in controller) writer.WriteLine(entry);
                }
                foreach(var page in touched)
                    writer.WriteLine($"touch {page.Key} {page.Value}");
            }
        }

        private bool KeepEvent()
        {
            if(!bounded || events.Count < 65536) return true;
            dropped++;
            return false;
        }

        private ulong Now => cpu.TimeHandle.TotalElapsedTime.TotalNanoseconds;

        public void Watch(int id, IGPIO line, bool timeline = false)
        {
            var signal = new Signal();
            signals.Add(id, signal);
            ((IGPIOWithHooks)line).AddStateChangedHook(high =>
            {
                if(high)
                {
                    if(signal.Count++ == 0) signal.First = Now;
                    signal.Last = Now;
                }
                if(timeline && KeepEvent()) events.Add($"line {total} {Now} {id} {(high ? 1 : 0)}");
            });
        }

        private void Begin(ulong pc, uint size)
        {
            // The ARM hook index is a translation engine reason. Read IPSR instead.
            if(pendingInterrupt)
            {
                uint vector = (uint)cpu.GetRegister((int)CortexMRegisters.CPSR) & 511u;
                if(KeepEvent()) events.Add($"interrupt {total} {Now} {vector} 1");
                pendingInterrupt = false;
            }
            if(returnPc != 0 && pc == returnPc)
            {
                if(KeepEvent()) events.Add($"return {total} {Now}");
                returnPc = 0;
            }
            if(callback != 0 && pc == callback)
            {
                returnPc = (uint)cpu.LR & ~1u;
                if(KeepEvent()) events.Add($"enter {total} {Now} {(uint)cpu.GetRegister(2)}");
            }
        }

        private void Block(ulong pc, uint count)
        {
            if(count == 0) return;
            if(!blocks.TryGetValue(pc, out var block))
            {
                if(bounded && blocks.Count >= 65536)
                {
                    omittedBlocks++;
                    block = unattributed;
                }
                else
                {
                    block = new Totals { Entry = functions.Contains(pc) };
                    blocks.Add(pc, block);
                }
            }
            block.Visits++;
            block.Instructions += count;
            total += count;
            if(block.Entry)
            {
                var edge = (previous, previousCount, pc);
                if(edges.TryGetValue(edge, out var visits) || !bounded || edges.Count < 65536)
                    edges[edge] = visits + 1;
                else omittedEdges++;
            }
            previous = pc;
            previousCount = count;
            var sp = (uint)cpu.SP;
            samples++;
            if(sp < minimum)
            {
                minimum = sp;
                deepest = pc;
            }
        }

        private void Access(ulong pc, MemoryOperation operation, ulong address,
            ulong physical, uint width, ulong value)
        {
            // Profile-only summaries. Retain register values but no user samples.
            if(physical >= 0x52004140 && physical <= 0x52004157 &&
               (operation == MemoryOperation.MemoryIOWrite || operation == MemoryOperation.MemoryWrite))
            {
                if(controller.Count < 32)
                    controller.Add($"fmc {total} {physical} {width} {value}");
                else controllerDrops++;
                if(physical == 0x52004154 && width == 4) refreshSeen = (value & 0x3ffe) != 0;
            }
            if(operation != MemoryOperation.MemoryRead && operation != MemoryOperation.MemoryWrite) return;
            if(width > 0 && physical < 0xc4000000 && physical + width > 0xc0000000)
            {
                if(physical < 0xc0000000 || physical + width > 0xc4000000) crossings++;
                else
                {
                    if(!refreshSeen) early++;
                    if(previousEnd == physical) contiguous++;
                    if(previousLine == (physical >> 5)) sameLine++;
                    if((physical & 31) + width > 32) spans++;
                    previousLine = physical >> 5;
                    previousEnd = physical + width;
                    if(operation == MemoryOperation.MemoryRead) { reads++; readBytes += width; }
                    else { writes++; writeBytes += width; }
                }
            }
            // Mark distinct CPU data bytes, including accesses spanning two words.
            while(width > 0)
            {
                ulong key = physical & ~31UL;
                int bit = (int)(physical & 31);
                int length = Math.Min((int)width, 32 - bit);
                if(touched.TryGetValue(key, out var mask) || !bounded || touched.Count < 262144)
                    touched[key] = mask | ((uint.MaxValue >> (32 - length)) << bit);
                else omittedTouches++;
                physical += (uint)length;
                width -= (uint)length;
            }
        }

        private sealed class Totals
        {
            public ulong Visits, Instructions;
            public bool Entry;
        }

        private sealed class Signal
        {
            public ulong First, Last, Count;
        }

        private readonly Dictionary<int, Signal> signals = new Dictionary<int, Signal>();
        private readonly HashSet<ulong> functions = new HashSet<ulong>();
        private readonly Dictionary<ulong, Totals> blocks = new Dictionary<ulong, Totals>();
        private readonly Dictionary<(ulong, uint, ulong), ulong> edges = new Dictionary<(ulong, uint, ulong), ulong>();
        private readonly List<string> events = new List<string>();
        private readonly bool bounded;
        private readonly Totals unattributed = new Totals();
        private ulong dropped, omittedBlocks, omittedEdges, omittedTouches;
        private readonly ulong callback;
        private ulong total, previous, returnPc;
        private uint previousCount;
        private bool pendingInterrupt;
        private readonly CortexM cpu;
        private readonly bool traceMemory;
        private readonly List<string> controller = new List<string>();
        private ulong reads, writes, readBytes, writeBytes, contiguous, sameLine, spans, crossings;
        private ulong previousEnd, previousLine, controllerDrops, early;
        private bool refreshSeen;
        private readonly Dictionary<ulong, uint> touched = new Dictionary<ulong, uint>();
        private uint minimum = uint.MaxValue;
        private ulong deepest, samples;
    }
}
