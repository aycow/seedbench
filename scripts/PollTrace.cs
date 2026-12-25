using System.Collections.Generic;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals
{
    // Monitor extension. Observe MMIO without changing any read or write value.
    public static class PollTrace
    {
        public static void ObservePolling(this IBusController bus)
        {
            var history = new Queue<Entry>(16);
            var last = default(Entry);
            int repeats = 0;
            int reports = 0;
            foreach(var registration in bus.GetRegisteredPeripherals())
            {
                var start = registration.RegistrationPoint.Range.StartAddress;
                if(start < 0x40000000 || start >= 0x60000000) continue;
                var device = registration.Peripheral;
                var address = start - (ulong)registration.RegistrationPoint.Offset;
                uint Observe(uint value, long offset, string direction)
                {
                    if(!bus.TryGetCurrentCPU(out var cpu)) return value;
                    var entry = new Entry((ulong)cpu.PC, address + (ulong)offset, direction, value);
                    if(entry.Matches(last)) repeats++;
                    else
                    {
                        repeats = 1;
                        last = entry;
                        if(history.Count == 16) history.Dequeue();
                        history.Enqueue(entry);
                    }
                    if(repeats == 64 && direction == "read" && reports++ < 8)
                        device.Log(LogLevel.Warning, "POLL {0} x64. History: {1}", entry, string.Join(" | ", history));
                    return value;
                }
                bus.SetHookAfterPeripheralRead<uint>(device, (value, offset) => Observe(value, offset, "read"));
                bus.SetHookBeforePeripheralWrite<uint>(device, (value, offset) => Observe(value, offset, "write"));
            }
        }

        // Store values in the bounded queue. Format only when a report is emitted.
        private readonly struct Entry
        {
            public Entry(ulong pc, ulong address, string direction, uint value)
            {
                this.pc = pc;
                this.address = address;
                this.direction = direction;
                this.value = value;
            }

            public bool Matches(Entry other) => pc == other.pc && address == other.address
                && value == other.value && direction == other.direction;
            public override string ToString() =>
                $"PC=0x{pc:X8} {direction} 0x{address:X8}=0x{value:X8}";

            private readonly ulong pc, address;
            private readonly uint value;
            private readonly string direction;
        }
    }
}
