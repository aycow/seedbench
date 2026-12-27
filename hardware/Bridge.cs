using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Net.Sockets;
using System.Reflection;
using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using Antmicro.Renode.Core;
using Antmicro.Renode.Time;
using Antmicro.Renode.Peripherals.CPU;
using Antmicro.Renode.Peripherals.Analog;
using Antmicro.Renode.Peripherals.GPIOPort;
using Antmicro.Renode.Peripherals.Sound;
using Antmicro.Renode.Peripherals.DMA;

namespace Antmicro.Renode.Peripherals
{
    // Optional, bounded logic probe. Registered only in serial test sessions.
    public class WireProbe : SPI.ISPIPeripheral
    {
        public void Reset() { length = 0; }
        public void FinishTransmission() { }
        public byte Transmit(byte data) { Observe(data); return 0; }
        public void Observe(byte data)
        {
            if(length < bytes.Length) bytes[length++] = data;
        }
        public void Snapshot(BinaryWriter w)
        {
            w.Write(length);
            w.Write(bytes);
        }
        private int length;
        private readonly byte[] bytes = new byte[4096];
    }

    // One connection to the launching process. No monitor text or bus addresses
    // cross this interface. The machine is paused between virtual slices.
    public static class HardwareBridge
    {
        // Optional Windows scheduling experiment. Never request the older
        // system-wide behavior. No change to virtual time or CPU settings.
        private sealed class TimerRequest : IDisposable
        {
            [DllImport("winmm.dll")]
            private static extern uint timeBeginPeriod(uint period);
            [DllImport("winmm.dll")]
            private static extern uint timeEndPeriod(uint period);
            public bool Enable()
            {
                if(!active && OperatingSystem.IsWindowsVersionAtLeast(10, 0, 19041))
                    active = timeBeginPeriod(1) == 0;
                return active;
            }
            public void Dispose()
            {
                if(active) timeEndPeriod(1);
            }
            private bool active;
        }

        // Diagnostics only, queried between slices. The pinned CPU has no
        // public native byte counter. Missing private members report -1.
        private static void Memory(BinaryWriter writer, CortexM cpu, int buffers)
        {
            var info = GC.GetGCMemoryInfo();
            writer.Write(GC.GetTotalMemory(false));
            writer.Write(info.HeapSizeBytes);
            writer.Write(info.TotalCommittedBytes);
            writer.Write(info.FragmentedBytes);
            writer.Write(GC.GetTotalAllocatedBytes(true));
            writer.Write(GC.GetTotalPauseDuration().Ticks * 100L);
            for(int i = 0; i < 3; ++i) writer.Write((long)GC.CollectionCount(i));
            writer.Write((long)buffers);
            writer.Write(System.Runtime.GCSettings.IsServerGC ? 1L : 0L);
            const BindingFlags flags = BindingFlags.NonPublic | BindingFlags.Instance;
            var manager = typeof(TranslationCPU).GetField("memoryManager", flags)?.GetValue(cpu);
            var pointers = manager?.GetType().GetField("ourPointers", flags)?.GetValue(manager)
                as ConcurrentDictionary<IntPtr, long>;
            var sizes = pointers?.Values;
            writer.Write(sizes?.Sum() ?? -1L);
            writer.Write((long)(sizes?.Count ?? -1));
            writer.Write(sizes?.DefaultIfEmpty(0).Max() ?? -1L);
            // Unified tlib code buffer on Windows: power-of-two cache + 1 KiB prologue.
            var matches = sizes?.Where(n => n >= 33555456 && ((n-1024) & (n-1025)) == 0).ToArray();
            writer.Write(matches?.Length == 1 ? matches[0] : -1L);
        }

        private sealed class Pulse
        {
            public ulong Rise, Fall, Period, High, Edges;
            public void Edge(ulong now, bool high)
            {
                Edges++;
                if(!high) { Fall = now; return; }
                if(Rise > 0 && Fall > Rise && now > Fall)
                {
                    Period = now - Rise;
                    High = Fall - Rise;
                }
                Rise = now;
            }
        }

        // Pinned Renode 1.17.1, one machine, one owner. Keep the clock domain
        // and dispatcher threads alive between requests. Grant exactly the
        // current input's duration. No background advancement or lookahead.
        // This uses the bounded loop from MasterTimeSource.RunFor with the
        // lifecycle separated from the individual grants. Startup checks all
        // internal signatures before changing any machine state.
        private sealed class StreamClock : IDisposable
        {
            private delegate bool Advance(out TimeInterval elapsed, TimeInterval? limit);
            private Advance advance;
            private Action wait;
            private IDisposable started, active, domain;
            private Emulation owner;

            public void Open(Emulation emulation, Machine machine)
            {
                if(owner != null || emulation.IsStarted) throw new InvalidOperationException();
                const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                var master = emulation.MasterTimeSource;
                var type = typeof(TimeSourceBase);
                var start = type.GetMethod("ObtainStartedState", flags).CreateDelegate<Func<IDisposable>>(master);
                var activate = type.GetMethod("ObtainSourceActiveState", flags).CreateDelegate<Func<IDisposable>>(master);
                wait = type.GetMethod("WaitIfBlocked", flags).CreateDelegate<Action>(master);
                advance = type.GetMethod("InnerExecute", flags).CreateDelegate<Advance>(master);
                typeof(MasterTimeSource).GetMethod("EnsureDispatcherExited", flags).Invoke(master, null);
                owner = emulation;
                emulation.ExternalsManager.Start();
                machine.Start();
                started = start();
                active = activate();
                domain = TimeDomainsManager.Instance.RegisterCurrentThread(
                    () => new TimeStamp(master.ElapsedVirtualTime, master.Domain));
            }

            // A single master dispatch per supplied block, capped at 100 ms.
            // The per-CPU instruction clock, SAI timer and DMA still execute
            // individually. Never grant beyond actual input or a timed edge.
            public void Fast(bool enable)
            {
                if(owner == null) throw new InvalidOperationException();
                var master = owner.MasterTimeSource;
                if(enable)
                {
                    if(fast) return;
                    saved = master.Quantum;
                    master.Quantum = TimeInterval.FromMicroseconds(100000);
                }
                else if(fast) master.Quantum = saved;
                fast = enable;
            }

            private bool fast;
            private TimeInterval saved;

            public void Run(Emulation emulation, TimeInterval span)
            {
                if(owner == null)
                {
                    emulation.RunFor(span);
                    return;
                }
                while(span.Ticks > 0)
                {
                    wait();
                    advance(out var elapsed, span);
                    span -= elapsed;
                }
            }

            public void Dispose()
            {
                if(owner == null) return;
                Fast(false);
                using(started)
                using(active)
                using(domain) { }
                owner.PauseAll();
                owner = null;
                domain = active = started = null;
            }
        }

        public static void ServeSeed(this CortexM cpu, H7Sai sai, Stereo24 codec,
            H7StreamDma dma, int port, string token)
        {
            var emulation = EmulationManager.Instance.CurrentEmulation;
            var machine = (Machine)emulation.Machines.Single();
            var ports = new STM32_GPIOPort[9];
            var inputs = new Potentiometer[14];
            for(int i = 0; i < ports.Length; i++)
                if(!machine.TryGetByName("sysbus.gpio" + (char)('A'+i), out ports[i]))
                    throw new InvalidOperationException("GPIO port missing");
            for(int i = 0; i < inputs.Length; i++)
                if(!machine.TryGetByName("sysbus.adc1.analog" + i, out inputs[i]))
                    throw new InvalidOperationException("ADC source missing");
            WireProbe spi;
            WireProbe uart = null;
            UART.STM32F7_USART serial = null;
            if(machine.TryGetByName("sysbus.spi1.probe", out spi))
            {
                if(!machine.TryGetByName("sysbus.usart1", out serial)) throw new InvalidOperationException();
                uart = new WireProbe();
                serial.CharReceived += uart.Observe;
            }
            var adc = Array.Empty<byte>();
            var dac = Array.Empty<byte>();
            var pulses = new Dictionary<int, Pulse>();
            using(var timer = new TimerRequest())
            using(var clock = new StreamClock())
            using(var peer = new TcpClient("127.0.0.1", port))
            using(var stream = peer.GetStream())
            using(var reader = new BinaryReader(stream))
            using(var writer = new BinaryWriter(new BufferedStream(stream, 65536)))
            {
                peer.NoDelay = true;
                writer.Write(System.Text.Encoding.ASCII.GetBytes(token));
                writer.Flush();
                while(true)
                {
                    int op = reader.ReadInt32();
                    int id = reader.ReadInt32();
                    long value = reader.ReadInt64();
                    switch(op)
                    {
                        case 0: return;
                        case 1:
                            if(value < 0 || value > 10000000000L) throw new InvalidDataException();
                            if(value > 0) clock.Run(emulation, TimeInterval.FromNanoseconds((ulong)value));
                            break;
                        case 2:
                            ports[id / 16].OnGPIO(id % 16, value != 0);
                            break;
                        case 3:
                            inputs[id].SetPercentage(value / 10000m);
                            break;
                        case 4:
                            var gpio = ports[id / 16];
                            writer.Write(gpio.ReadDoubleWord(0));
                            writer.Write(gpio.ReadDoubleWord(16));
                            writer.Write(gpio.ReadDoubleWord(20));
                            break;
                        case 5:
                            writer.Write(cpu.ExecutedInstructions);
                            writer.Write(sai.Slots);
                            writer.Write(sai.SlotRate);
                            writer.Write(sai.Underruns);
                            writer.Write(sai.Overruns);
                            for(int i = 0; i < 3; i++)
                            {
                                writer.Write(dma.Transfers(i));
                                writer.Write(dma.TransferErrors(i));
                                writer.Write(dma.ConfiguredLength(i));
                            }
                            break;
                        case 6:
                            if(id < 1 || id > 16384 || sai.SlotRate != 96029 || sai.Slots % 2 != 0)
                                throw new InvalidDataException("Stream requires an aligned 48 kHz stereo SAI");
                            if(adc.Length != id * 4)
                            {
                                adc = new byte[id * 4];
                                dac = new byte[id * 4];
                            }
                            int offset = 0;
                            while(offset < adc.Length)
                            {
                                int n = stream.Read(adc, offset, adc.Length - offset);
                                if(n == 0) throw new EndOfStreamException();
                                offset += n;
                            }
                            var before = sai.Slots;
                            codec.SetBuffers(adc, dac);
                            var period = (1000000000UL + sai.SlotRate - 1) / sai.SlotRate;
                            clock.Run(emulation, TimeInterval.FromNanoseconds((ulong)id * 2 * period));
                            if(codec.Written != dac.Length || codec.InputSlots != id * 2 ||
                               sai.Slots - before != (ulong)id * 2)
                                throw new InvalidDataException("SAI stream stopped or changed rate");
                            writer.Write(dac);
                            break;
                        case 7:
                            var pulse = new Pulse();
                            pulses.Add(id, pulse);
                            ((IGPIOWithHooks)ports[id / 16].Connections[id % 16])
                                .AddStateChangedHook(level => pulse.Edge(
                                    cpu.TimeHandle.TotalElapsedTime.TotalNanoseconds, level));
                            break;
                        case 8:
                            var p = pulses[id];
                            writer.Write(p.Period);
                            writer.Write(p.High);
                            writer.Write(p.Edges);
                            break;
                        case 9:
                            Memory(writer, cpu, adc.Length+dac.Length);
                            break;
                        case 10:
                            writer.Write((uint)cpu.PC);
                            writer.Write((uint)cpu.GetRegister((int)CortexMRegisters.CPSR) & 511u);
                            writer.Write(cpu.IsHalted ? 1u : 0u);
                            break;
                        case 13:
                            if(serial == null || value < 0 || value > 255) throw new InvalidOperationException();
                            serial.WriteChar((byte)value);
                            break;
                        case 12:
                            if(spi == null || uart == null) throw new InvalidOperationException();
                            spi.Snapshot(writer);
                            uart.Snapshot(writer);
                            break;
                        case 14:
                            // The caller selects this only in uninstrumented stream sessions.
                            if(id == 1)
                            {
                                if(!machine.TryGetByName("sysbus.d2", out Memory.MappedMemory d2) ||
                                    d2.Size != 0x48000)
                                    throw new InvalidOperationException("Seed D2 memory unavailable");
                                dma.AudioEndpoints(sai, d2);
                            }
                            else if(id == 0) dma.AudioEndpoints(null, null);
                            else if(id != 2) throw new InvalidDataException("Invalid audio path");
                            writer.Write(dma.DirectBeats);
                            break;
                        case 15:
                            if(id == 1) clock.Open(emulation, machine);
                            else if(id == 0)
                            {
                                dma.SkipStableIRQ = sai.SkipStableIRQ = false;
                                clock.Dispose();
                            }
                            else throw new InvalidDataException("Invalid clock mode");
                            break;
                        case 33:
                            if(id != 0 && (id != 1 || sai.SlotRate != 96029 || sai.Slots % 2 != 0))
                                throw new InvalidDataException("Expected persistent 48 kHz stereo stream");
                            clock.Fast(id == 1);
                            dma.SkipStableIRQ = sai.SkipStableIRQ = id == 1;
                            break;
                        case 11:
                            writer.Write(timer.Enable() ? 1u : 0u);
                            break;
                        default: throw new InvalidDataException("Unknown command");
                    }
                    writer.Write(emulation.MasterTimeSource.ElapsedVirtualTime.TotalNanoseconds);
                    writer.Flush();
                }
            }
        }
    }
}
