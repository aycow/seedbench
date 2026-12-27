using System;
using System.Collections.Generic;
using System.Diagnostics;
using Antmicro.Renode.Core;
using Antmicro.Renode.Core.Structure;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals.Sound
{
    public interface IStereoEndpoint : IPeripheral
    {
        uint Adc(int channel);
        void Dac(int channel, uint word);
    }

    // Free protocol, stereo MSB-justified data. One virtual clock edge per slot.
    public sealed class H7Sai : NullRegistrationPointPeripheralContainer<IStereoEndpoint>,
        IDoubleWordPeripheral, IKnownSize, IDisposable
    {
        public H7Sai(IMachine machine, IDoubleWordPeripheral rcc,
            IDoubleWordPeripheral kernel, uint hse) : base(machine)
        {
            this.rcc = rcc;
            this.kernel = kernel;
            this.hse = hse;
            clock = machine.ObtainManagedThread(Shift, 1, "SAI slots", this);
        }

        public void Dispose() => clock.Dispose();
        public override void Reset()
        {
            clock.Stop();
            SlotRate = 0;
            Slots = 0;
            FirstSlotTicks = 0;
            HostTicks = HostBytes = 0;
            Underruns = Overruns = 0;
            global = 0;
            a.Reset();
            b.Reset();
            IRQ.Unset();
        }

        public long Size => 0x400;
        public GPIO TxRequest { get; } = new GPIO();
        public GPIO RxRequest { get; } = new GPIO();
        public GPIO IRQ { get; } = new GPIO();
        public uint SlotRate { get; private set; }
        public ulong Slots { get; private set; }
        public int Underruns { get; private set; }
        public int Overruns { get; private set; }

        public uint ReadDoubleWord(long offset)
        {
            if(offset == 0) return global;
            if(offset > 0x40) return 0;
            var block = offset < 0x24 ? a : b;
            switch((offset - 4) % 32)
            {
                case 0: return block.Control;
                case 4: return block.Control2;
                case 8: return block.Frame;
                case 12: return block.Slot;
                case 16: return block.Mask;
                case 20: return block.Status;
                case 28:
                    uint word = block.Fifo.Count == 0 ? 0 : block.Fifo.Dequeue();
                    UpdateIRQ();
                    return word;
                default: return 0;
            }
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            if(offset == 0) { global = value; return; }
            if(offset > 0x40) return;
            var block = offset < 0x24 ? a : b;
            switch((offset - 4) % 32)
            {
                case 0:
                    block.Control = value;
                    // HAL starts DMA and polls for the first word before SAIEN.
                    if(block == a && a.Dma && a.Request) Pulse(TxRequest);
                    if(block == a) ConfigureClock();
                    break;
                case 4:
                    if((value & 8) != 0) block.Fifo.Clear();
                    block.Control2 = value & ~8u;
                    break;
                case 8: block.Frame = value; break;
                case 12: block.Slot = value; break;
                case 16: block.Mask = value; break;
                case 24: block.Errors &= ~value; break;
                case 28:
                    if(block.Fifo.Count < 8) block.Fifo.Enqueue(value & 0xffffff);
                    break;
            }
            UpdateIRQ((offset - 4) % 32 != 28);
        }

        private void ConfigureClock()
        {
            clock.Stop();
            SlotRate = 0;
            if(!a.Enabled) return;
            var source = rcc.ReadDoubleWord(0x28);
            var pll = kernel.ReadDoubleWord(0);
            var m = (source >> 20) & 63;
            var n = (pll & 511) + 1;
            var p = ((pll >> 9) & 127) + 1;
            var divider = Math.Max(1u, (a.Control >> 20) & 63);
            var ratio = (a.Control & (1u << 26)) != 0 ? 512 : 256;
            if((kernel.ReadDoubleWord(0x10) & 7) != 2 || (source & 3) != 2 ||
               (rcc.ReadDoubleWord(0) & (1u << 29)) == 0 || m == 0 ||
               (a.Control & 0x80c03) != 0 || !a.Valid)
            {
                a.Errors |= 4; // wrong clock configuration
                return;
            }
            SlotRate = (uint)Math.Round((double)hse * n * a.Count / m / p / divider / ratio);
            clock.Frequency = SlotRate;
            clock.Start();
        }

        public bool Measure { get; set; }
        public long FirstSlotTicks { get; private set; }
        public long HostTicks { get; private set; }
        public long HostBytes { get; private set; }

        private void Shift()
        {
            if(!Measure) { ShiftSlot(); return; }
            var allocated = GC.GetAllocatedBytesForCurrentThread();
            var start = Stopwatch.GetTimestamp();
            ShiftSlot();
            HostTicks += Stopwatch.GetTimestamp() - start;
            HostBytes += GC.GetAllocatedBytesForCurrentThread() - allocated;
        }

        private void ShiftSlot()
        {
            if(Slots == 0) FirstSlotTicks = Stopwatch.GetTimestamp();
            int channel = (int)(Slots++ % a.Count);
            if((a.Frame & (1 << 17)) == 0) channel ^= 1;
            uint tx = 0;
            if(a.Fifo.Count == 0)
            {
                a.Errors |= 1;
                Underruns++;
            }
            else tx = a.Fifo.Dequeue();
            RegisteredPeripheral?.Dac(channel, tx);
            if(a.Dma && a.Request) Pulse(TxRequest);

            if(b.Enabled && (b.Control & 0xc03) == 0x403 && b.Valid && b.Frame == a.Frame)
            {
                uint rx = RegisteredPeripheral?.Adc(channel) ?? 0;
                if(b.Fifo.Count == 8)
                {
                    b.Errors |= 1;
                    Overruns++;
                }
                else b.Fifo.Enqueue(rx & 0xffffff);
                if(b.Dma && b.Request) Pulse(RxRequest);
            }
            UpdateIRQ();
        }

        private static void Pulse(GPIO line)
        {
            line.Set();
            line.Unset();
        }

        public bool SkipStableIRQ { get; set; }

        private void UpdateIRQ(bool registerWrite = false)
        {
            // A mask write always refreshes the line. Data movement alone
            // cannot assert an interrupt while both masks are clear.
            if(SkipStableIRQ && !registerWrite && (a.Mask | b.Mask) == 0) return;
            IRQ.Set(((a.Status & a.Mask | b.Status & b.Mask) & 0x7f) != 0);
        }

        private sealed class Block
        {
            public Block(bool receive) { this.receive = receive; }
            public void Reset()
            {
                Control = Control2 = Frame = Slot = Mask = Errors = 0;
                Fifo.Clear();
            }
            public uint Count => ((Slot >> 8) & 15) + 1;
            public uint Width => ((Slot >> 6) & 3) == 2 ? 32u : 16u;
            public bool Valid => (Control & 0x11fc) == 0xc0 && Width == 32 && Count == 2
                && (Control2 & 7) <= 4 && (Control2 & 0xc020) == 0
                && (Slot & 0x3001f) == 0x30000 && (Frame & 0x50000) == 0x10000
                && (Frame & 255) + 1 == Count * Width && ((Frame >> 8) & 127) + 1 == Width;
            public bool Enabled => (Control & 0x10000) != 0;
            public bool Dma => (Control & 0x20000) != 0;
            public bool Request
            {
                get
                {
                    int threshold = (int)(Control2 & 7) * 2;
                    return receive ? Fifo.Count >= Math.Max(1, threshold)
                                   : Fifo.Count <= Math.Min(7, threshold);
                }
            }
            public uint Status
            {
                get
                {
                    uint count = (uint)Fifo.Count;
                    uint level = count == 0 ? 0 : count / 2 + 1;
                    return (level << 16) | (Request ? 8u : 0) | Errors;
                }
            }
            public uint Control, Control2, Frame, Slot, Mask, Errors;
            public readonly Queue<uint> Fifo = new Queue<uint>();
            private readonly bool receive;
        }

        private readonly Block a = new Block(false), b = new Block(true);
        private readonly IManagedThread clock;
        private readonly IDoubleWordPeripheral rcc, kernel;
        private readonly uint hse;
        private uint global;
    }
}
