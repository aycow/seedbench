// Based on STM32H7_ADC.cs in Renode Infrastructure 137582f.
// Copyright (c) 2010-2026 Antmicro. MIT, see THIRD_PARTY_NOTICES.md.
// H750 variant with 20 channels and explicit DMA arguments.
using Antmicro.Renode.Core;
using Antmicro.Renode.Peripherals.DMA;

namespace Antmicro.Renode.Peripherals.Analog
{
    // H750 ADC1 has channel indices 0 through 19. Use Renode's sequencer,
    // data register, voltage inputs and DMA handshake for all conversions.
    public sealed class H750Adc : STM32_ADC_Common
    {
        public H750Adc(IMachine machine, IDMA dmaPeripheral, int dmaChannel,
                       double referenceVoltage, uint externalEventFrequency)
            : base(machine, referenceVoltage, externalEventFrequency, dmaChannel, dmaPeripheral,
                watchdogCount: 3, channelCount: 20, resolutionRange: ResolutionRange.Bits8_16,
                samplingTime: SamplingTime.PerChannel, hasChannelPreselection: true,
                hasChannelSequence: true, hasCalibration: true, hasLinearityCalibration: true,
                hasPrescaler: true, hasVbatPin: true, hasChannelSelect: false,
                hasPowerRegister: false, hasOffset: true, hasDifferentialMode: true,
                dualMode: true, hasChannelInjection: true, hasSeparateThresholdRegisters: true,
                hasScanDirection: false)
        { }
    }
}
