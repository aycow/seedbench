using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using Antmicro.Renode.Core;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals.DMA
{
    // Direct mode, one data unit per rising request from the DMAMUX.
    public sealed class H7StreamDma : IDoubleWordPeripheral, IKnownSize,
        IGPIOReceiver, INumberedGPIOOutput
    {
        public H7StreamDma(IMachine machine)
        {
            bus = machine.GetSystemBus(this);
            Connections = Enumerable.Range(0, 8).ToDictionary(i => i, i => (IGPIO)new GPIO());
            Reset();
        }

        public void Reset()
        {
            HostTicks = HostBytes = 0;
            for(int i = 0; i < 8; ++i)
            {
                streams[i] = new Stream();
                Connections[i].Unset();
            }
        }

        public long Size => 0x400;
        public IReadOnlyDictionary<int, IGPIO> Connections { get; }
        public uint InterruptMask => (uint)Connections.Sum(pair => pair.Value.IsSet ? 1 << pair.Key : 0);
        public uint Wraps(int id) => streams[id].Wraps;
        public uint Transfers(int id) => streams[id].Transfers;
        public uint ConfiguredLength(int id) => streams[id].Length;
        public uint TransferErrors(int id) => streams[id].Errors;

        public uint ReadDoubleWord(long offset)
        {
            if(offset < 8)
            {
                uint result = 0;
                for(int i = 0; i < 4; ++i)
                    result |= streams[offset + i].Flags << shifts[i];
                return result;
            }
            if(offset < 16 || offset >= 0xd0) return 0;
            var stream = streams[(offset - 16) / 24];
            switch((offset - 16) % 24)
            {
                case 0: return stream.CR;
                case 4: return stream.Remaining;
                case 8: return stream.PAR;
                case 12: return stream.M0AR;
                case 20: return stream.FCR;
                default: return 0;
            }
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            if(offset < 8 || offset >= 0xd0) return;
            if(offset < 16)
            {
                for(int i = 0; i < 4; ++i)
                {
                    int index = (int)offset - 8 + i;
                    streams[index].Flags &= ~(value >> shifts[i]);
                    UpdateIRQ(index);
                }
                return;
            }
            int id = (int)(offset - 16) / 24;
            var stream = streams[id];
            switch((offset - 16) % 24)
            {
                case 0:
                    if(!stream.Enabled && (value & 1) != 0) stream.Length = stream.Remaining;
                    stream.CR = value;
                    break;
                case 4: if(!stream.Enabled) stream.Remaining = value & 0xffff; break;
                case 8: if(!stream.Enabled) stream.PAR = value; break;
                case 12: if(!stream.Enabled) stream.M0AR = value; break;
                case 20: stream.FCR = value; break;
            }
            UpdateIRQ(id);
        }

        // Optional, declared only on a plain audio session after validating the
        // fixed Seed map. Keep single-beat timing and the normal DMAMUX,
        // stream accounting and IRQ paths. Disabled for watchpoints/profiling.
        public void AudioEndpoints(IDoubleWordPeripheral serial, IDoubleWordPeripheral ram)
        {
            audio = serial;
            d2 = ram;
            DirectBeats = 0;
        }
        public long DirectBeats { get; private set; }
        private IDoubleWordPeripheral audio, d2;
        public bool Measure { get; set; }
        public bool BulkCopy { get; set; }
        public bool SkipStableIRQ { get; set; }
        public long HostTicks { get; private set; }
        public long HostBytes { get; private set; }

        public void OnGPIO(int number, bool value)
        {
            var s = streams[number];
            if(!value || !s.Enabled || s.Remaining == 0) return;
            if(!Measure) { Transfer(number, s); return; }
            var allocated = GC.GetAllocatedBytesForCurrentThread();
            var start = Stopwatch.GetTimestamp();
            Transfer(number, s);
            HostTicks += Stopwatch.GetTimestamp() - start;
            HostBytes += GC.GetAllocatedBytesForCurrentThread() - allocated;
        }

        private void Transfer(int number, Stream s)
        {
            int psize = 1 << (int)((s.CR >> 11) & 3);
            int msize = 1 << (int)((s.CR >> 13) & 3);
            // Reject bursts, DBM, PINCOS, memory-to-memory and peripheral flow control.
            if(psize > 4 || psize != msize || (s.CR & 0x1e480a0) != 0 || (s.FCR & 4) != 0)
            {
                s.Flags |= 8; // TEIF on unsupported transfer configuration
                s.Errors++;
                s.CR &= ~1u;
                UpdateIRQ(number);
                return;
            }
            uint index = s.Length - s.Remaining;
            uint memory = s.M0AR + ((s.CR & 0x400) == 0 ? 0 : index * (uint)msize);
            uint peripheral = s.PAR + ((s.CR & 0x200) == 0 ? 0 : index * (uint)psize);
            bool tx = (s.CR & 0x40) != 0;
            CopyBeat(tx ? memory : peripheral, tx ? peripheral : memory, psize);
            s.Transfers++;
            s.Remaining--;
            // CR and flag writes and every error always refresh the output.
            // Between boundaries a successful beat changes neither IRQ input.
            if(SkipStableIRQ && s.Remaining != 0 && s.Remaining != s.Length / 2) return;
            if(s.Remaining == s.Length / 2) s.Flags |= 16;
            if(s.Remaining == 0)
            {
                s.Flags |= 32;
                if((s.CR & 0x100) != 0)
                {
                    s.Remaining = s.Length;
                    s.Wraps++;
                }
                else s.CR &= ~1u;
            }
            UpdateIRQ(number);
        }

        private void CopyBeat(uint source, uint destination, int bytes)
        {
            if(audio != null && d2 != null && !BulkCopy && bytes == 4 && ((source | destination) & 3) == 0)
            {
                if(destination == 0x40015820 && source >= 0x30000000 && source < 0x30048000)
                {
                    audio.WriteDoubleWord(0x20, d2.ReadDoubleWord(source - 0x30000000));
                    DirectBeats++;
                    return;
                }
                if(source == 0x40015840 && destination >= 0x30000000 && destination < 0x30048000)
                {
                    d2.WriteDoubleWord(destination - 0x30000000, audio.ReadDoubleWord(0x40));
                    DirectBeats++;
                    return;
                }
            }
            // A request always moves exactly one equal-width unit. Keep both
            // accesses on the bus, including SAI DR side effects and bus hooks.
            if(BulkCopy || ((source | destination) & (bytes - 1)) != 0)
            {
                var width = (TransferType)bytes;
                DmaEngine.IssueCopy(bus, new Request(source, destination, bytes, width, width));
                return;
            }
            switch(bytes)
            {
                case 1: bus.WriteByte(destination, bus.ReadByte(source)); break;
                case 2: bus.WriteWord(destination, bus.ReadWord(source)); break;
                case 4: bus.WriteDoubleWord(destination, bus.ReadDoubleWord(source)); break;
                default: throw new ArgumentOutOfRangeException(nameof(bytes));
            }
        }

        private void UpdateIRQ(int id)
        {
            var s = streams[id];
            Connections[id].Set((s.Flags & ((s.CR & 0x1e) << 1)) != 0);
        }

        private sealed class Stream
        {
            public bool Enabled => (CR & 1) != 0;
            public uint CR, Remaining, Length, PAR, M0AR, Flags, Wraps, Transfers, Errors;
            public uint FCR = 0x21;
        }
        private static readonly int[] shifts = { 0, 6, 16, 22 };
        private readonly Stream[] streams = new Stream[8];
        private readonly IBusController bus;
    }
}
