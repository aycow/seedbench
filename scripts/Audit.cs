using System.IO;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals
{
    public static class Audit
    {
        // Use bus reads to check the image seen by the machine on both sides of execution.
        public static void ReadImage(this IBusController bus, ulong start, int size, string path)
        {
            File.WriteAllBytes(path, bus.ReadBytes(start, size, onlyMemory: true));
        }
    }
}
