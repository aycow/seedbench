using System;
using System.IO;

namespace Antmicro.Renode.Peripherals.Sound
{
    // Digital left-justified boundary. Samples in SAI DR are right-aligned.
    public sealed class Pcm3060 : Stereo24 {}
    public sealed class Tac5242 : Stereo24 {}

    // Common PCM16 host representation. No analog filtering or codec register bus.
    public abstract class Stereo24 : IStereoEndpoint
    {
        public void Reset()
        {
            adcSlot = dacSlot = 0;
            Written = 0;
        }

        public void Open(string input, int captureFrames)
        {
            SetBuffers(File.ReadAllBytes(input), new byte[checked(captureFrames * 4)]);
        }

        public void SetBuffers(byte[] input, byte[] output)
        {
            if(input.Length % 4 != 0 || output.Length % 4 != 0)
                throw new InvalidDataException("Partial PCM16 frame");
            Reset();
            adc = input;
            dac = output;
        }

        public void Save(string output)
        {
            using(var file = File.Create(output)) file.Write(dac, 0, Written);
        }

        public uint Adc(int channel)
        {
            int index = 4 * (adcSlot++ / 2) + 2 * channel;
            if(index >= adc.Length) return 0;
            return (uint)(adc[index] << 8 | adc[index + 1] << 16);
        }

        public void Dac(int channel, uint word)
        {
            int index = 4 * (dacSlot++ / 2) + 2 * channel;
            if(index >= dac.Length) return;
            dac[index] = (byte)(word >> 8);
            dac[index + 1] = (byte)(word >> 16);
            Written += 2;
        }

        public int Written { get; private set; }
        public int InputSlots => adcSlot;
        private int adcSlot, dacSlot;
        private byte[] adc = Array.Empty<byte>(), dac = Array.Empty<byte>();
    }
}
