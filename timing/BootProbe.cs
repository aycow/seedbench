using System.IO;
using System.Diagnostics;
using Antmicro.Renode.Logging.Profiling;
using Antmicro.Renode.Peripherals.CPU;
namespace Antmicro.Renode.Peripherals
{
    // Dedicated boot run only. Do not install alongside a data recorder.
    public static class BootProbe
    {
        public static void ProfileSetup(this CortexM cpu,string path)
        {
            writer = new BinaryWriter(new BufferedStream(File.Create(path),65536));
            count=0;
            cpu.SetHookAtMemoryAccess((pc, op, a, p, width, value)=>{
                if(p==0xe000ed14 || p>=0xe000ed94 && p<=0xe000edb8 ||
                    p>=0x52004140 && p<=0x52004154 || p>=0x58024400 && p<=0x58024454 ||
                    p==0x52002000 || p==0x52005000 || p==0x58024818)
                {
                    if(count>=65536){count=65537;return;}
                    count++;
                    writer.Write((uint)pc);writer.Write((uint)op);writer.Write((uint)p);writer.Write((uint)value);
                }
            });
        }
        public static void SaveSetup(this CortexM cpu)
        {
            writer.Dispose();
            if(count>65536) throw new System.InvalidOperationException("boot event budget");
        }
        private static BinaryWriter writer;
        private static int count;
    }
}
