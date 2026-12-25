using System;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    // LDO supply with instantaneous voltage settling.
    public sealed class H7Power : IDoubleWordPeripheral, IKnownSize
    {
        public H7Power() { Reset(); }
        public void Reset()
        {
            Array.Clear(reg, 0, reg.Length);
            reg[0] = 0xf000c000;
            reg[3] = 0x6;
            reg[6] = 0x4000;
        }
        public uint ReadDoubleWord(long offset)
        {
            switch(offset)
            {
                case 4: return (reg[6] & 0xc000) | 0x2000;
                case 12: return reg[3] | ((reg[3] & 0x3000000) != 0 ? 1u << 26 : 0);
                case 24: return reg[6] | 0x2000;
                default: return reg[offset / 4];
            }
        }
        public void WriteDoubleWord(long offset, uint value)
        {
            reg[offset / 4] = value;
        }
        public long Size => 0x400;
        private readonly uint[] reg = new uint[256];
    }
}

namespace Antmicro.Renode.Peripherals.MemoryControllers
{
    public sealed class H7Fmc : IDoubleWordPeripheral, IKnownSize
    {
        public void Reset()
        {
            Array.Clear(reg, 0, reg.Length);
            Stage = 0;
        }
        public int Stage { get; private set; }
        public bool Ready => Stage == 4 && (reg[0x154/4] & 0x3ffe) != 0;
        public uint ReadDoubleWord(long offset) => reg[offset / 4];
        public void WriteDoubleWord(long offset, uint value)
        {
            if(offset == 0x158) return; // SDSR, commands complete synchronously
            reg[offset / 4] = value;
            if(offset != 0x150) return;
            // Bank 1: clock enable, precharge all, auto-refresh, load mode.
            var mode = (int)(value & 7);
            if((value & 16) != 0 && mode == 1) Stage = 1;
            else if((value & 16) != 0 && Stage > 0 && mode == Stage + 1) Stage++;
            else Stage = 0;
        }
        public long Size => 0x1000;
        private readonly uint[] reg = new uint[1024];
    }
}

namespace Antmicro.Renode.Peripherals.SPI
{
    public sealed class IS25LP064A : GenericSpiFlash
    {
        public IS25LP064A(Memory.MappedMemory underlyingMemory)
            : base(underlyingMemory, 0x9d, 0x60, 0x17, writeStatusCanSetWriteEnable: false) {}

        public byte ReadParameters { get; private set; }
        public bool QuadEnabled => (ReadRegister(Register.Status) & 0x40) != 0;

        protected override void RecognizeOperation(byte command)
        {
            bool armed = resetEnabled;
            resetEnabled = command == 0x66;
            switch(command)
            {
                case 0x66:
                case 0x99:
                    if(armed && command == 0x99)
                    {
                        statusRegister.Reset();
                        ReadParameters = 0;
                    }
                    currentOperation.State = NORFlash.DecodedOperation.OperationState.HandleCommand;
                    break;
                case 0xc0:
                    currentOperation.State = NORFlash.DecodedOperation.OperationState.HandleCommand;
                    currentOperation.Operation = NORFlash.DecodedOperation.OperationType.WriteRegister;
                    currentOperation.Register = (uint)Register.VolatileConfiguration;
                    break;
                default: base.RecognizeOperation(command); break;
            }
        }

        protected override void WriteRegister(Register register, byte data)
        {
            if(register == Register.VolatileConfiguration) ReadParameters = data;
            else base.WriteRegister(register, data);
        }
        private bool resetEnabled;
    }
}

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    // RCC PLL3DIVR through D2CCIP1R. The stock RCC owns all other offsets.
    public sealed class H7KernelClocks : IDoubleWordPeripheral, IKnownSize
    {
        public H7KernelClocks() { Reset(); }
        public void Reset()
        {
            Array.Clear(reg, 0, reg.Length);
            reg[0] = 0x01010280;
        }
        public uint ReadDoubleWord(long offset) => reg[offset / 4];
        public void WriteDoubleWord(long offset, uint value) => reg[offset / 4] = value;
        public long Size => 0x14;
        private readonly uint[] reg = new uint[5];
    }
}

namespace Antmicro.Renode.Peripherals.Timers
{
    // Renode 1.17.1 resets CNT on EGR.UG but leaves the preloaded ARR
    // pending until a natural wrap. A 32-bit timer then runs to 0xffffffff
    // before its first interrupt. Latch ARR on an enabled software update.
    [AllowedTranslations(AllowedTranslation.ByteToDoubleWord | AllowedTranslation.WordToDoubleWord)]
    public sealed class H7GeneralTimer : STM32_Timer, IDoubleWordPeripheral
    {
        public H7GeneralTimer(Antmicro.Renode.Core.IMachine machine, ulong frequency, uint initialLimit)
            : base(machine, frequency, initialLimit) { }

        public new void WriteDoubleWord(long offset, uint value)
        {
            base.WriteDoubleWord(offset, value);
            const uint ARPE = 1u << 7, UDIS = 1u << 1;
            if(offset == 0x14 && (value & 1) != 0 && (ReadDoubleWord(0) & (ARPE | UDIS)) == ARPE)
            {
                var reload = ReadDoubleWord(0x2c);
                if(reload != 0) Limit = reload;
            }
        }
    }
}
