#pragma once

// Ten milliseconds at 48 kHz. One step per stereo frame, never per channel.
// Emergency mute and faults still bypass the ramp and silence the endpoint.
class MonitorRamp {
    double current_ = 0, target_ = 0, step_ = 0;
    unsigned remaining_ = 0;
public:
    void reset(double value) noexcept {
        current_ = target_ = value;
        remaining_ = 0;
    }
    void set(double value) noexcept {
        if (target_ == value) return;
        target_ = value;
        remaining_ = 480;
        step_ = (target_ - current_) / remaining_;
    }
    double next() noexcept {
        if (remaining_) current_ = --remaining_ ? current_ + step_ : target_;
        return current_;
    }
};
