#pragma once
#include <atomic>
#include <cstdint>
#include <cstring>
#include <memory>
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

namespace sb33 {
struct QueueStats {
    int64_t fault;
    int64_t stopped;
    int64_t transfer;
    int64_t target;
    int64_t low;
    int64_t high;
    int64_t capacity;
    int64_t captured;
    int64_t pulled;
    int64_t produced;
    int64_t submitted;
    int64_t discarded;
    int64_t pending;
    int64_t peak;
    int64_t input;
    int64_t inflight;
    int64_t output;
    int64_t rejected;
    int64_t repeated;
    int64_t faded;
    int64_t initial_silence;
    int64_t recovery_silence;
    int64_t underruns;
    int64_t overruns;
    int64_t recoveries;
    int64_t recovering;
    int64_t primed;
    int64_t renders;
    int64_t capture_calls;
    int64_t last_capture_qpc;
    int64_t last_pull_qpc;
    int64_t last_push_qpc;
    int64_t last_render_qpc;
    int64_t service_ticks;
    int64_t age_ticks;
    int64_t max_age_ticks;
    int64_t oldest_ticks;
    int64_t padding;
    int64_t presentation_ticks;
    int64_t drift;
    int64_t min_drift;
    int64_t max_drift;
    int64_t last_id;
    int64_t spin_us, wake_ticks, max_wake_ticks, wake_samples, wake_p99_us, wake_p999_us;
};
static_assert(sizeof(QueueStats) == 49 * sizeof(int64_t));
static_assert(std::atomic<int64_t>::is_always_lock_free);

// Live-only 48 kHz PCM16 stereo transport. Exactly one writer for each cursor.
// capture -> pull -> push -> retire. A slot cannot be reused until it has
// passed through firmware AND retired at the presentation boundary.
#ifdef _MSC_VER
#pragma warning(push)
#pragma warning(disable:4324) // Intentional cache-line separation across producers.
#endif
class Queue final {
    using Counter = std::atomic<int64_t>;
    static constexpr int64_t cap = 32768;
    static constexpr int64_t mask = cap - 1;
    static constexpr int fade_length = 32;
    static constexpr int64_t min64(int64_t a, int64_t b) noexcept { return a < b ? a : b; }
    static constexpr int64_t max64(int64_t a, int64_t b) noexcept { return a > b ? a : b; }
    struct Frame {
        int16_t raw[2]{};
        int16_t wet[2]{};
        Counter arrival{0}; // Stats may sample this as the consumer retires a slot.
    };
    std::unique_ptr<Frame[]> data_{new Frame[cap]()};
    const int64_t n_, target_;
    int64_t freq_{0}, spin_us_{0};
    Counter wake_{0}, wake_max_{0}, wake_samples_{0};
    // Bounds in microseconds. 1-us bins through 1024, then 64-us bins.
    // Overflow quantiles report -1. Exact observed maximum is in QPC ticks.
    static constexpr int bins = 2049;
    Counter histogram_[bins];
    int64_t quantile(int64_t rank) const noexcept {
        if (!rank) return 0;
        for (int i=0; i<bins-1; ++i) {
            rank -= histogram_[i].load(std::memory_order_relaxed);
            if (rank<=0) return i<1024 ? i+1 : 1024+(i-1023)*64;
        }
        return -1;
    }
    static int64_t configured_spin() noexcept {
        wchar_t buf[24]{};
        const DWORD size = GetEnvironmentVariableW(L"SEEDBENCH_M33_SPIN_US",buf,24);
        if (!size || size>=24) return 0;
        int64_t value=0;
        for (DWORD i=0; i<size; ++i) {
            if (buf[i]<L'0' || buf[i]>L'9') return 0;
            value=min64(100,value*10+(buf[i]-L'0'));
        }
        return value;
    }
    HANDLE available_{nullptr};
    Counter fault_{0}, stopped_{0};
    alignas(64) Counter captured_{0}, peak_{0}, packets_{0}, capture_qpc_{0};
    Counter rejected_{0}, overruns_{0}, max_packet_{0};
    alignas(64) Counter pulled_{0}, produced_{0}, pull_qpc_{0}, push_qpc_{0}, service_{0};
    alignas(64) Counter retired_{0}, discarded_{0}, faded_{0}, startup_{0}, missing_{0};
    Counter underruns_{0}, recoveries_{0}, recovering_{0}, primed_{0}, rendered_{0};
    Counter render_qpc_{0}, age_{0}, max_age_{0}, padding_{0}, presentation_{0};
    Counter drift_{0}, drift_low_{0}, drift_high_{0}, last_id_{-1}, high_{0}, low_{0};
    int64_t render_frames_ = 0, drift_origin_ = 0, excess_runs_ = 0;
    int ramp_ = 0;
    int16_t last_[4]{}, anchor_[4]{};
    int64_t now() const noexcept {
#ifdef SB33_TEST_QPC
        return SB33_TEST_QPC();
#else
        LARGE_INTEGER q{};
        QueryPerformanceCounter(&q);
        return q.QuadPart;
#endif
    }
    void fail(int code) noexcept {
        int64_t expected = 0;
        fault_.compare_exchange_strong(expected, code);
        stop();
    }
public:
    explicit Queue(uint32_t transfer, uint32_t target_frames)
        : n_(transfer), target_(target_frames) {
        LARGE_INTEGER freq{};
        QueryPerformanceFrequency(&freq);
        freq_ = freq.QuadPart;
        for (auto& count : histogram_) count.store(0,std::memory_order_relaxed);
        spin_us_ = configured_spin();
        available_ = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        if (!available_ || freq_ <= 0 || n_ < 32 || n_ > 4096 ||
            target_ < 1 || target_ > cap-4096) fail(3);
        high_ = target_ + n_ - 1;
        low_ = target_ - min64(n_,target_);
    }
    // Stop, join both native and worker threads, then destroy on the owner.
    ~Queue() { if (available_) CloseHandle(available_); }
    Queue(const Queue&) = delete;
    Queue& operator=(const Queue&) = delete;
    void stop() noexcept {
        stopped_ = 1;
        if (available_) SetEvent(available_);
    }
    int fault() const noexcept { return static_cast<int>(fault_.load()); }

    int64_t deliveredAge() const noexcept {
        return primed_.load() && !recovering_.load() ? age_.load() : 0;
    }
    bool capture(const int16_t* stereo, uint32_t frames, int64_t qpc) noexcept {
        if (stopped_) return false;
        if (!stereo || !frames) { fail(2); return false; }
        if (qpc < capture_qpc_) { fail(4); return false; }
        const int64_t head = captured_, outstanding = head - retired_.load();
        if (outstanding + frames > cap) {
            rejected_ += frames;
            ++overruns_;
            fail(1); // Never overwrite an unexecuted input or unconsumed result.
            return false;
        }
        for (uint32_t i = 0; i < frames; ++i) {
            auto& frame = data_[(head+i)&mask];
            frame.raw[0] = stereo[2*i];
            frame.raw[1] = stereo[2*i+1];
            frame.arrival.store(qpc, std::memory_order_relaxed);
        }
        ++packets_;
        max_packet_ = max64(max_packet_,frames);
        capture_qpc_ = qpc;
        peak_ = max64(peak_,outstanding+frames);
        captured_.store(head+frames, std::memory_order_release);
        if (head+frames-pulled_.load() >= n_) SetEvent(available_);
        return true;
    }

    // ARM worker only. Exactly one outstanding request, without a callback wait.
    int pull(int16_t* stereo, uint32_t frames, uint32_t timeout_ms) noexcept {
        if (stopped_) return -1;
        const int64_t first = pulled_;
        if (!stereo || frames != n_ || first != produced_) { fail(2); return -1; }
        const auto start = GetTickCount64();
        if (spin_us_ && timeout_ms && captured_.load(std::memory_order_acquire)-first<n_) {
            const int64_t until=now()+freq_*spin_us_/1000000;
            do {
                YieldProcessor();
                if (stopped_) return -1;
                if (captured_.load(std::memory_order_acquire)-first>=n_) break;
            } while (now()<until);
        }
        while (captured_.load(std::memory_order_acquire)-first < n_) {
            if (stopped_) return -1;
            const auto elapsed = GetTickCount64()-start;
            if (elapsed >= timeout_ms) return 0;
            const DWORD result = WaitForSingleObject(available_, timeout_ms-static_cast<DWORD>(elapsed));
            if (result == WAIT_TIMEOUT) return stopped_ ? -1 : 0;
            if (result != WAIT_OBJECT_0) { fail(3); return -1; }
        }
        if (stopped_) return -1;
        const int64_t lag=max64(0,now()-data_[(first+n_-1)&mask].arrival.load());
        wake_=lag;
        wake_max_=max64(lag,wake_max_);
        const int64_t us=lag>=freq_ ? 1000000 : lag*1000000/freq_;
        const int64_t bucket=us<1024 ? us : min64(bins-1,1024+(us-1024)/64);
        histogram_[bucket].fetch_add(1,std::memory_order_relaxed);
        ++wake_samples_;
        for (uint32_t i = 0; i < frames; ++i) {
            const auto& frame = data_[(first+i)&mask];
            stereo[2*i] = frame.raw[0];
            stereo[2*i+1] = frame.raw[1];
        }
        pull_qpc_ = now();
        pulled_ = first+n_;
        return 1;
    }

    bool push(const int16_t* stereo, uint32_t frames) noexcept {
        if (stopped_) return false;
        const int64_t first = produced_;
        if (!stereo || frames != n_ || pulled_ != first+n_) { fail(2); return false; }
        for (uint32_t i = 0; i < frames; ++i) {
            auto& frame = data_[(first+i)&mask];
            frame.wet[0] = stereo[2*i];
            frame.wet[1] = stereo[2*i+1];
        }
        const int64_t stamp = now();
        push_qpc_ = stamp;
        service_ = stamp - pull_qpc_;
        produced_.store(first+n_,std::memory_order_release);
        return true;
    }


    void render(int16_t* stereo, uint32_t frames, int64_t qpc,
                uint32_t devicePadding = 0, int16_t* dry = nullptr) noexcept {
        if (!stereo || frames > cap) { fail(2); return; }
        if (!frames) return;
        std::memset(stereo,0,frames*4);
        if (dry) std::memset(dry,0,frames*4);
        if (stopped_) return;
        if (qpc < render_qpc_) { fail(4); return; }
        ++rendered_;
        render_qpc_ = qpc;
        padding_ = devicePadding;

        const int64_t first = retired_, done = produced_.load(std::memory_order_acquire);
        const int64_t head = captured_.load(std::memory_order_acquire);
        const int64_t pending = head-first, ready = done-first;
        const int64_t quantum = max64(frames,max64(max_packet_,n_));
        const int64_t target = max64(frames,target_);
        high_ = target + quantum - 1;
        low_ = max64(0,target-quantum);
        render_frames_ += frames;
        if (rendered_ == 1) drift_origin_ = head-render_frames_;
        const int64_t delta = head-render_frames_-drift_origin_;
        drift_ = delta;
        drift_low_ = min64(drift_low_,delta);
        drift_high_ = max64(drift_high_,delta);

        if (!primed_) {
            if (pending < target || ready < frames) {
                startup_ += frames;
                return;
            }
            primed_ = 1;
        }
        // Packet phase can move the waterline by up to a packet. Require
        // persistent excess before trimming outside a recovery episode.
        excess_runs_ = pending > high_ ? excess_runs_+1 : 0;
        const bool repair = recovering_ || excess_runs_ >= 4;
        const int64_t excess = max64(0,pending-target);
        // Once late, discard only completed output. Bound older audio even
        // while ARM is catching up. Never touch an unprocessed input.
        int64_t skip = 0;
        if (repair) {
            if (excess > quantum || ready >= excess+frames) skip = min64(excess,ready);
            else skip = min64(excess,max64(0,ready-frames));
        }
        const int64_t count = min64(frames,ready-skip);
        if (skip || (recovering_ && !ramp_ && count && !last_[0] && !last_[1])) {
            ramp_ = fade_length;
            std::memcpy(anchor_,last_,sizeof(last_));
        }
        const bool gap = count < frames;
        if (count) {
            const int64_t arrival = data_[(first+skip)&mask].arrival.load(std::memory_order_relaxed);
            const int64_t age = max64(0,qpc-arrival);
            age_ = age;
            max_age_ = max64(max_age_,age);
            presentation_ = age + (freq_*devicePadding)/48000;
            last_id_ = first+skip+count-1;
        }
        int64_t modified = 0;
        for (int64_t i = 0; i < count; ++i) {
            const auto& f = data_[(first+skip+i)&mask];
            const int tail = gap ? static_cast<int>(min64(fade_length,count-i-1)) : fade_length;
            int32_t sample[4] = {f.wet[0],f.wet[1],f.raw[0],f.raw[1]};
            if (tail < fade_length || ramp_) {
                ++modified;
                for (int k=0; k<4; ++k) {
                    const int32_t blend = (anchor_[k]*(ramp_ ? ramp_-1 : 0) + sample[k]*(fade_length-(ramp_ ? ramp_-1 : 0)))/fade_length;
                    sample[k] = (blend*tail)/fade_length;
                }
                if (ramp_) --ramp_;
            }
            for (int k=0;k<4;++k) last_[k] = static_cast<int16_t>(sample[k]);
            stereo[2*i] = last_[0]; stereo[2*i+1] = last_[1];
            if (dry) { dry[2*i] = last_[2]; dry[2*i+1] = last_[3]; }
        }
        faded_ += modified;
        if (gap) {
            ++underruns_;
            missing_ += frames-count;
            recovering_ = 1;
            std::memset(last_,0,sizeof(last_));
            std::memset(anchor_,0,sizeof(anchor_));
            ramp_ = fade_length;
        } else if (repair && pending-skip <= target) {
            ++recoveries_;
            recovering_ = 0;
            excess_runs_ = 0;
        }
        retired_.store(first+skip+count,std::memory_order_release);
        discarded_ += skip;
    }

    QueueStats stats() const noexcept {
        QueueStats s{};
        s.fault=fault_; s.stopped=stopped_; s.transfer=n_; s.target=target_;
        s.low=low_; s.high=high_; s.capacity=cap;
        // Reverse cursor order keeps the conservation equation true under
        // concurrent production. Cross-thread telemetry is not a global barrier.
        s.discarded=discarded_;
        const int64_t retired = retired_.load();
        s.submitted=retired-s.discarded;
        s.produced=produced_; s.pulled=pulled_; s.captured=captured_;
        s.pending=s.captured-retired; s.peak=peak_;
        s.input=s.captured-s.pulled; s.inflight=s.pulled-s.produced;
        s.output=s.produced-retired;
        s.rejected=rejected_; s.faded=faded_; s.initial_silence=startup_;
        s.recovery_silence=missing_; s.underruns=underruns_; s.overruns=overruns_;
        s.recoveries=recoveries_; s.recovering=recovering_; s.primed=primed_;
        s.renders=rendered_; s.capture_calls=packets_;
        s.last_capture_qpc=capture_qpc_; s.last_pull_qpc=pull_qpc_;
        s.last_push_qpc=push_qpc_; s.last_render_qpc=render_qpc_;
        s.service_ticks=service_; s.age_ticks=age_; s.max_age_ticks=max_age_;
        if (s.pending) s.oldest_ticks=max64(0,now()-data_[retired&mask].arrival.load());
        s.padding=padding_; s.presentation_ticks=presentation_;
        s.drift=drift_; s.min_drift=drift_low_; s.max_drift=drift_high_;
        s.last_id=last_id_;
        s.spin_us=spin_us_;
        s.wake_ticks=wake_; s.max_wake_ticks=wake_max_; s.wake_samples=wake_samples_;
        s.wake_p99_us=quantile((s.wake_samples*99+99)/100);
        s.wake_p999_us=quantile((s.wake_samples*999+999)/1000);
        return s;
    }
};
#ifdef _MSC_VER
#pragma warning(pop)
#endif
} // namespace sb33
