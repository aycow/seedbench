using System;
using System.IO;
using Antmicro.Renode.Peripherals.CPU;
namespace Antmicro.Renode.Peripherals
{
    public static class ConditionProbe
    {
        public static void WatchConditions(this CortexM cpu, string sites, string output)
        {
            file = new BinaryWriter(new BufferedStream(File.Create(output),65536));
            count=0;
            foreach(var line in File.ReadAllLines(sites))
            {
                var site = UInt32.Parse(line);
                cpu.AddHook(site, (c, address) => {
                    if(count++ >= 131072) return;
                    file.Write((uint)address);
                    file.Write((uint)cpu.GetRegister((int)CortexMRegisters.CPSR));
                });
            }
        }
        public static void FlushConditions(this CortexM cpu)
        {
            file.Dispose();
            if(count>131072) throw new InvalidOperationException("Predicate observation budget exhausted");
        }
        private static BinaryWriter file;
        private static ulong count;
    }
}
