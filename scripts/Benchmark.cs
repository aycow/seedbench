using System;
using System.Diagnostics;
using Antmicro.Renode.Peripherals.CPU;

namespace Antmicro.Renode.Peripherals
{
    // Optional host diagnostics. The block probe runs in a separate measurement.
    public static class Benchmark
    {
        public static void StartBlockTiming(this CortexM cpu)
        {
            cpu.SetHookAtBlockBegin((pc, size) => start = Stopwatch.GetTimestamp());
            cpu.SetHookAtBlockEnd((pc, count) =>
            {
                ticks += Stopwatch.GetTimestamp() - start;
                blocks++;
                instructions += count;
            });
        }

        public static string BlockTiming(this CortexM cpu) => $"BLOCKS {ticks} {blocks} {instructions}";

        public static string HostMark(this CortexM cpu, Sound.H7Sai sai, string label)
        {
            var ticks = Stopwatch.GetTimestamp();
            var unixUs = DateTime.UtcNow.Ticks / 10 - 62135596800000000L;
            var allocated = GC.GetTotalAllocatedBytes(true);
            return $"MARK {label} {ticks} {Stopwatch.Frequency} {unixUs} {allocated} {cpu.ExecutedInstructions} {sai.Slots} {sai.FirstSlotTicks}";
        }

        private static long start, ticks, blocks, instructions;
    }
}
