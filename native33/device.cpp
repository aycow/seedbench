// SeedBench M33. One event-driven COM owner. No stream opens at load or discovery.
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <avrt.h>
#include <wrl/client.h>
#include <atomic>
#include <memory>
#include <cstring>
#include <algorithm>
#include <cmath>
#include <array>
#include "monitor_ramp.hpp"
#include <string>
#include "queue.hpp"

namespace {
using Microsoft::WRL::ComPtr;
using i64 = int64_t;
using u32 = uint32_t;
using Atom = std::atomic<i64>;
constexpr u32 RATE = 48000, MAXFR = 8192, N = 256;
constexpr u32 AUTO_FMT = 0x88000000; // AUTOCONVERTPCM + SRC_DEFAULT_QUALITY
constexpr HRESULT streamStall = HRESULT_FROM_WIN32(ERROR_TIMEOUT);
constexpr HRESULT queueFault = MAKE_HRESULT(SEVERITY_ERROR,FACILITY_ITF,501);
constexpr HRESULT dcFault = MAKE_HRESULT(SEVERITY_ERROR,FACILITY_ITF,502);
constexpr HRESULT finiteFault = MAKE_HRESULT(SEVERITY_ERROR,FACILITY_ITF,503);
constexpr HRESULT queueTooSmall = MAKE_HRESULT(SEVERITY_ERROR,FACILITY_ITF,504);
#define EXPORT extern "C" __declspec(dllexport)
#define CHECK(x) do { HRESULT h_ = (x); if (FAILED(h_)) return h_; } while(false)
i64 qpc() noexcept { LARGE_INTEGER t; QueryPerformanceCounter(&t); return t.QuadPart; }
i64 frequency() noexcept { LARGE_INTEGER t; QueryPerformanceFrequency(&t); return t.QuadPart; }
struct Event {
    HANDLE h;
    explicit Event(bool manual=false) : h(CreateEventW(nullptr, manual, FALSE, nullptr)) {}
    ~Event() { if (h) CloseHandle(h); }
};
struct Apartment {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    ~Apartment(){ if(SUCCEEDED(hr)) CoUninitialize(); }
};
struct Profile {
    DWORD index=0;
    HANDLE h=nullptr;
    explicit Profile(int mode){
        if(mode) h=AvSetMmThreadCharacteristicsW(mode==1?L"Audio":L"Pro Audio",&index);
    }
    ~Profile(){ if(h) AvRevertMmThreadCharacteristics(h); }
};
template <typename T>
void maxLog(Atom& a, T n) noexcept { if (i64(n)>a.load(std::memory_order_relaxed)) a.store(n,std::memory_order_relaxed); }

enum Mode { Shared, Client3, Exclusive };
struct Config {
    int mode, period, frames, target, direct, routing, out_route, mmcss, priority, ideal, pin;
};
struct Mix {
    int muted, protect;
    float volume, gain, dry;
    bool valid() const noexcept {
        return volume>=0 && volume<=1 && gain>=0 && gain<=4 && dry>=0 && dry<=1;
    }
};
struct Levels {
    std::atomic<int> muted{1}, protect{1};
    std::atomic<float> volume{0}, gain{1}, dry{0};
    void set(Mix m) noexcept {
        if(m.muted) muted=1;
        volume=m.volume; gain=m.gain; dry=m.dry; protect=m.protect;
        if(!m.muted) muted=0;
    }
};
static_assert(std::atomic<float>::is_always_lock_free);
WAVEFORMATEX pcm(u32 rate=RATE, WORD bits=16, WORD tag=1) {
    WORD width = WORD(bits / 4);
    return {tag, 2, rate, rate*width, width, bits, 0};
}
HRESULT activate(const wchar_t* id, bool capture, IAudioClient** result) {
    if(!id || !*id) return E_INVALIDARG;
    ComPtr<IMMDeviceEnumerator> e;
    CHECK(CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&e)));
    ComPtr<IMMDevice> endpoint; CHECK(e->GetDevice(id,&endpoint));
    ComPtr<IMMEndpoint> dir; CHECK(endpoint.As(&dir));
    EDataFlow flow; CHECK(dir->GetDataFlow(&flow));
    if(flow!=(capture?eCapture:eRender)) return E_INVALIDARG;
    return endpoint->Activate(__uuidof(IAudioClient),CLSCTX_ALL,nullptr,reinterpret_cast<void**>(result));
}
struct Endpoint {
    Event wake;
    ComPtr<IAudioClient> client;
    ComPtr<IAudioCaptureClient> src;
    ComPtr<IAudioRenderClient> sink;
    u32 size=0, period=0, target=0, mixRate=0;
    REFERENCE_TIME latency=-1, minimum=0, normal=0;
    bool exclusive=false, started=false;
    ~Endpoint(){if(started) client->Stop();}
    HRESULT open(const wchar_t* id, bool input, Config c) {
        if(!wake.h) return E_OUTOFMEMORY;
        CHECK(activate(id,input,&client));
        CHECK(client->GetDevicePeriod(&normal,&minimum));
        WAVEFORMATEX* mix=nullptr;
        CHECK(client->GetMixFormat(&mix));
        mixRate=mix->nSamplesPerSec;
        CoTaskMemFree(mix);
        auto fmt=pcm();
        constexpr DWORD event=AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        if(c.mode==Exclusive) {
            exclusive=true;
            if(S_OK!=client->IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE,&fmt,nullptr))
                return AUDCLNT_E_UNSUPPORTED_FORMAT;
            REFERENCE_TIME interval=c.period ? (i64(c.period)*10000000+RATE/2)/RATE : minimum;
            if(interval<minimum || interval<=0) return AUDCLNT_E_INVALID_DEVICE_PERIOD;
            CHECK(client->Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE,event,interval,interval,&fmt,nullptr));
        } else if(c.mode==Client3) {
            ComPtr<IAudioClient3> cl; CHECK(client.As(&cl));
            u32 def=0, base=0, lo=0, hi=0;
            CHECK(cl->GetSharedModeEnginePeriod(&fmt,&def,&base,&lo,&hi));
            period=c.period?u32(c.period):lo;
            if(!base || period<lo || period>hi || period%base) return AUDCLNT_E_INVALID_DEVICE_PERIOD;
            CHECK(cl->InitializeSharedAudioStream(event,period,&fmt,nullptr));
        } else {
            period=u32((normal*RATE+5000000)/10000000);
            if(c.period && u32(c.period)!=period) return AUDCLNT_E_INVALID_DEVICE_PERIOD;
            CHECK(client->Initialize(AUDCLNT_SHAREMODE_SHARED,event|AUTO_FMT|AUDCLNT_STREAMFLAGS_NOPERSIST,
                                     0,0,&fmt,nullptr));
        }
        CHECK(client->GetBufferSize(&size));
        if(!size || size>MAXFR) return AUDCLNT_E_BUFFER_SIZE_ERROR;
        if(exclusive) period=size;
        if(!period || period>MAXFR) return AUDCLNT_E_INVALID_DEVICE_PERIOD;
        // Shared endpoint reserve is 1 period plus a 25% wake-up allowance.
        target=exclusive?size:std::min(size,period+(period+3)/4);
        if(FAILED(client->GetStreamLatency(&latency))) latency=-1;
        CHECK(client->SetEventHandle(wake.h));
        if(input) return client->GetService(IID_PPV_ARGS(&src));
        return client->GetService(IID_PPV_ARGS(&sink));
    }
    HRESULT start(){ CHECK(client->Start());started=true;return S_OK;}
};

#define DEVICE_FIELDS(X) \
 X(thread_id) X(ideal_set) X(pin_set) X(mmcss_priority) X(migrations) X(first_cpu) X(last_cpu) X(wakeups) X(rate) X(freq) X(active) X(stage) X(error) X(mmcss) X(capture_rate) X(render_rate) X(capture_period) X(render_period) \
 X(capture_size) X(render_size) X(render_target) X(capture_latency) X(render_latency) X(captured) X(rendered) \
 X(capture_calls) X(render_calls) X(first_flags) X(discontinuities) X(timestamp_errors) X(silent_input) \
 X(input_peak) X(output_peak) X(input_max) X(output_max) X(input_clips) X(output_clips) X(activity) X(nonzero) \
 X(padding) X(max_padding) X(empty_padding) X(max_packet) X(max_write) X(max_capture_interval) X(max_render_interval) \
 X(capture_late) X(render_late) X(capture_first_qpc) X(capture_last_qpc) X(render_first_qpc) X(render_last_qpc) \
 X(first_input_position) X(last_input_position) X(first_input_time) X(last_input_time) X(max_capture_age) \
 X(last_capture_age) X(first_output_qpc) X(first_input_qpc) X(submission_qpc) X(dev_cpu_100ns) \
 X(direct_pending) X(direct_submitted) X(direct_silence) X(direct_discarded) X(direct_gaps) X(direct_age) X(direct_max_age) X(direct_primed) X(flushes) X(muted) X(initial_silence)
#define NAME(n) #n " "
constexpr char names[]=DEVICE_FIELDS(NAME);
#undef NAME
struct Stats {
#define FIELD(n) Atom n{0};
    DEVICE_FIELDS(FIELD)
#undef FIELD
    std::array<Atom,N> captureIntervals{},renderIntervals{},captureJitter{},renderJitter{},age{},presentation{};
    void bucket(std::array<Atom,N>& hist, i64 dt) noexcept {
        if(dt>=0) hist[std::min(i64(N-1),dt*8000/freq.load())].fetch_add(1,std::memory_order_relaxed);
    }
    void clock(bool input,i64 time) noexcept {
        auto& first=input?capture_first_qpc:render_first_qpc;
        auto& last=input?capture_last_qpc:render_last_qpc;
        if(!first) first=time;
        if(last) {
            auto dt=time-last;
            auto period=(input?capture_period:render_period).load()*freq/RATE;
            maxLog(input?max_capture_interval:max_render_interval,dt);
            bucket(input?captureIntervals:renderIntervals,dt);
            bucket(input?captureJitter:renderJitter,std::abs(dt-period));
            if(dt>period*3/2) ++(input?capture_late:render_late);
        }
        last=time;
    }
};

// Direct reference buffers only enough arriving frames for an endpoint packet.
// Timestamps are measured at host arrival, not ADC sampling.
struct Direct {
    int policy=2; // 1 raw, 2 elastic, 3 reserve one capture period
    static constexpr u32 MASK=32767;
    std::array<int16_t,2*(MASK+1)> samples{};
    std::array<i64,MASK+1> stamp{};
    i64 write=0,read=0;
    void capture(const int16_t* raw,u32 n,i64 now,Stats& s) noexcept {
        if(write-read+n>MASK+1) {
            i64 drop=write-read+n-MASK-1;
            read+=drop;
            s.direct_discarded+=drop;
        }
        for(u32 i=0;i<n;++i,++write) {
            auto j=write&MASK;
            samples[j*2]=raw[i*2];samples[j*2+1]=raw[i*2+1];
            stamp[j]=now;
        }
        s.direct_pending=write-read;
    }
    void render(int16_t* raw,u32 n,i64 now,Stats& s) noexcept {
        if(write-read<n || (!s.direct_primed && policy==3 && write-read<n+s.capture_period)) {
            if(s.direct_primed) ++s.direct_gaps;
            else s.initial_silence+=n;
            s.direct_silence+=n;
            std::memset(raw,0,n*4);
            return;
        }
        s.direct_primed=1;
        // Raw mode trims every extra packet for the original timing-floor
        // experiment. Elastic mode tolerates reversed event order by retaining
        // one packet if it arrives early. Guard also primes that reserve.
        const auto reserve=policy==1?i64(0):s.capture_period.load();
        if(write-read>=n+s.capture_period+reserve) {
            auto excess=write-read-n-reserve;
            read+=excess;s.direct_discarded+=excess;
        }
        s.direct_age=now-stamp[read&MASK];
        maxLog(s.direct_max_age,s.direct_age.load());
        for(u32 i=0;i<n;++i,++read){
            auto j=read&MASK;
            raw[i*2]=samples[j*2];raw[i*2+1]=samples[j*2+1];
        }
        s.direct_pending=write-read;
        s.direct_submitted+=n;
    }
};
struct Device {
    Config c;
    std::wstring outId,inId;
    std::unique_ptr<sb33::Queue> queue;
    std::unique_ptr<Direct> direct;
    Event stop{true},ready{true},mute;
    Levels mix;
    Stats s;
    std::array<int16_t,MAXFR*2> wet{},dry{},raw{};
    double last[2]{},hp[2]{};
    MonitorRamp levelRamp, dryRamp;
    int dcRun[2]{};
    HANDLE thread=nullptr;
    Device(Config config,const wchar_t* out,const wchar_t* in,Mix levels):
        c(config),outId(out),inId(in) {
        s.freq=frequency();s.rate=RATE;s.muted=1;
        levels.muted=1;mix.set(levels);
        if(c.direct) { direct=std::make_unique<Direct>(); direct->policy=c.direct; }
        else queue=std::make_unique<sb33::Queue>(c.frames,c.target);
    }
    ~Device(){if(thread) CloseHandle(thread);}
    bool accepts(const int16_t* src,u32 n,i64 now) noexcept {
        float gain=mix.gain.load();
        int peak=0,clips=0;
        for(u32 i=0;i<2*n;i+=2) {
            int l=src?src[i]:0,r=src?src[i+1]:0;
            switch(c.routing){
            case 1:r=l;break;
            case 2:l=r;break;
            case 3:l=r=(l+r)/2;break;
            case 4:std::swap(l,r);break;
            }
            int maximum=std::max(std::abs(l),std::abs(r));
            l=int(l*gain);r=int(r*gain);
            maximum=std::max(maximum,std::max(std::abs(l),std::abs(r)));
            if(maximum>=32767) ++clips;
            peak=std::max(peak,maximum);
            raw[i]=int16_t(std::clamp(l,-32768,32767));
            raw[i+1]=int16_t(std::clamp(r,-32768,32767));
        }
        s.input_clips+=clips;
        s.input_peak=peak;
        maxLog(s.input_max,peak);
        if(peak>=104){++s.activity;if(!s.first_input_qpc)s.first_input_qpc=now;}
        if(direct){direct->capture(raw.data(),n,now,s);return true;}
        return queue->capture(raw.data(),n,now);
    }
    HRESULT receive(Endpoint& ep) noexcept {
        for(unsigned packet=0;packet<(ep.exclusive?1u:8u);++packet){
            if(!ep.exclusive){
                u32 available=0;CHECK(ep.src->GetNextPacketSize(&available));
                if(!available) break;
            }
            BYTE* src=nullptr;u32 n=0;DWORD flags=0;
            UINT64 pos=0,ref=0;
            HRESULT hr=ep.src->GetBuffer(&src,&n,&flags,&pos,&ref);
            if(hr==AUDCLNT_S_BUFFER_EMPTY) break;
            CHECK(hr);
            const auto now=qpc();
            if(!n || n>MAXFR || (!src && !(flags&AUDCLNT_BUFFERFLAGS_SILENT))) {
                ep.src->ReleaseBuffer(0);return AUDCLNT_E_BUFFER_ERROR;
            }
            s.clock(true,now);
            if(!s.capture_calls) s.first_flags=flags;
            if(flags&AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY) ++s.discontinuities;
            if(flags&AUDCLNT_BUFFERFLAGS_SILENT){src=nullptr;s.silent_input+=n;}
            if(flags&AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR) ++s.timestamp_errors;
            else if(ref) {
                if(!s.first_input_time){s.first_input_time=i64(ref);s.first_input_position=i64(pos);}
                s.last_input_time=i64(ref);s.last_input_position=i64(pos);
                s.last_capture_age=now-i64(double(ref)*(double(s.freq)/1.e7));
                maxLog(s.max_capture_age,s.last_capture_age.load());
            }
            maxLog(s.max_packet,n);
            ++s.capture_calls;s.captured+=n;
            bool ok=accepts(reinterpret_cast<const int16_t*>(src),n,now);
            CHECK(ep.src->ReleaseBuffer(n));
            if(!ok) return queueFault;
        }
        return S_OK;
    }
    void quiet() noexcept {
        for(int i=0;i<2;i++){last[i]=hp[i]=0;dcRun[i]=0;}
        levelRamp.reset(0); dryRamp.reset(direct?0.f:mix.dry.load()); s.output_peak=0;
    }
    HRESULT protect(int16_t* target,u32 n) noexcept {
        dryRamp.set(direct?0.f:mix.dry.load());
        double level=mix.volume.load();
        int limit=mix.protect?3276:8191;
        int peak=0,clips=0;
        levelRamp.set(level);
        for(u32 i=0;i<2*n;i+=2) {
            const double fraction=dryRamp.next();
            double a=wet[i],b=wet[i+1];
            bool clipped=std::max(std::abs(a),std::abs(b))>=32767.;
            a+=(dry[i]-a)*fraction;b+=(dry[i+1]-b)*fraction;
            switch(c.out_route){
            case 1:b=0;break;
            case 2:a=0;break;
            case 3:a=b=(a+b)*.5;break;
            case 4:std::swap(a,b);break;
            }
            const double ramp=levelRamp.next();
            for(int j=0;j<2;++j) {
                const auto input=j?b:a;
                // Fault on persistent large near-constant samples. Always
                // DC-block the post-DAC signal regardless of limiter setting.
                if(std::abs(input)>8192 && std::abs(input-last[j])<=1){
                    if(++dcRun[j]>=4800) return dcFault;
                }else dcRun[j]=0;
                hp[j]=input-last[j]+.9987*hp[j];
                last[j]=input;
                double value=hp[j]*ramp;
                if(!std::isfinite(value)) return finiteFault;
                if(std::abs(value)>limit) clipped=true;
                auto v=int16_t(std::clamp(value,-double(limit),double(limit)));
                peak=std::max(peak,std::abs(int(v)));
                target[i+j]=v;
            }
            if(clipped) ++clips;
        }
        s.output_clips+=clips;s.output_peak=peak;
        return S_OK;
    }
    HRESULT prime(Endpoint& ep) noexcept {
        BYTE* p=nullptr;CHECK(ep.sink->GetBuffer(ep.target,&p));
        return ep.sink->ReleaseBuffer(ep.target,AUDCLNT_BUFFERFLAGS_SILENT);
    }
    HRESULT present(Endpoint& ep) noexcept {
        u32 padding=0;
        if(!ep.exclusive) {
            CHECK(ep.client->GetCurrentPadding(&padding));
            if(padding>ep.size) return AUDCLNT_E_BUFFER_ERROR;
            if(padding>=ep.target)return S_OK;
            if(!padding && s.render_calls && ep.target>ep.period) ++s.empty_padding;
        }
        auto n=ep.target-padding;
        auto now=qpc();
        s.clock(false,now);
        s.padding=padding;maxLog(s.max_padding,padding);
        maxLog(s.max_write,n);
        i64 age=0;
        if(direct) {
            auto before=s.direct_submitted.load();
            direct->render(wet.data(),n,now,s);
            if(s.direct_submitted>before) age=s.direct_age.load();
        }else{
            queue->render(wet.data(),n,now,padding,dry.data());
            if(queue->fault()) return queueFault;
            age=queue->deliveredAge();
        }
        BYTE* data=nullptr;CHECK(ep.sink->GetBuffer(n,&data));
        HRESULT status=S_OK;
        if(!mix.muted && data) status=protect(reinterpret_cast<int16_t*>(data),n);
        else quiet();
        bool silent=FAILED(status)||!data||mix.muted;
        CHECK(ep.sink->ReleaseBuffer(n,silent?AUDCLNT_BUFFERFLAGS_SILENT:0));
        CHECK(status);
        if(!data)return AUDCLNT_E_BUFFER_ERROR;
        auto after=qpc();
        if(!silent && s.output_peak) {
            maxLog(s.output_max,s.output_peak.load());
            if(!s.first_output_qpc)s.first_output_qpc=after;
            ++s.nonzero;
        }
        s.submission_qpc=after;
        if(age>0){
            s.bucket(s.age,age+after-now);
            s.bucket(s.presentation,age+after-now+padding*s.freq/RATE);
        }
        ++s.render_calls;
        s.rendered+=n;
        return S_OK;
    }
    HRESULT run(){
        Apartment apt;CHECK(apt.hr);
        Endpoint in,out;
        s.stage=1;CHECK(in.open(inId.c_str(),true,c));
        s.stage=2;CHECK(out.open(outId.c_str(),false,c));
        s.capture_rate=in.mixRate;s.render_rate=out.mixRate;
        s.capture_latency=in.latency;s.render_latency=out.latency;
        s.capture_period=in.period;s.render_period=out.period;
        s.capture_size=in.size;s.render_size=out.size;s.render_target=out.target;
        if(queue && u32(c.target)<out.period)return queueTooSmall;
        s.thread_id=GetCurrentThreadId();
        Profile prof(c.mmcss);s.mmcss=!!prof.h;
        if(prof.h) s.mmcss_priority=!!AvSetMmThreadPriority(prof.h,c.priority?AVRT_PRIORITY_HIGH:AVRT_PRIORITY_NORMAL);
        s.stage=3;CHECK(prime(out));
        s.stage=4;CHECK(in.start());
        s.stage=5;CHECK(out.start());
        // Registering MMCSS may reset affinity. Only opt-in test sessions
        // set a placement. Apply last and verify it on this private thread.
        if(c.ideal>=0) {
            PROCESSOR_NUMBER cpu{0,BYTE(c.ideal),0}, current{};
            s.ideal_set=SetThreadIdealProcessorEx(GetCurrentThread(),&cpu,nullptr)
                && GetThreadIdealProcessorEx(GetCurrentThread(),&current)
                && current.Group==0 && current.Number==cpu.Number;
        }
        if(c.pin>=0) {
            const DWORD_PTR mask=DWORD_PTR(1)<<c.pin;
            GROUP_AFFINITY actual{};
            s.pin_set=SetThreadAffinityMask(GetCurrentThread(),mask)!=0
                && GetThreadGroupAffinity(GetCurrentThread(),&actual)
                && actual.Group==0 && actual.Mask==mask;
        }
        s.stage=6;s.active=1;SetEvent(ready.h);
        HANDLE events[]={stop.h,mute.h,in.wake.h,out.wake.h};
        auto began=qpc();
        i64 lastOut=began;
        for(;;){
#ifdef SB_NEGATIVE_POLL
            // Private negative control only. Keep all endpoint, thread, ARM and
            // queue settings identical. Only the dispatch wait differs.
            auto action=WaitForMultipleObjects(4,events,FALSE,0);
            while(action==WAIT_TIMEOUT && qpc()-lastOut<s.freq*3/4) {
                Sleep(1);
                action=WaitForMultipleObjects(4,events,FALSE,0);
            }
#else
            auto action=WaitForMultipleObjects(4,events,FALSE,750);
#endif
            if(action==WAIT_OBJECT_0) return S_OK;
            DWORD cpu=GetCurrentProcessorNumber();
            if(!s.wakeups) s.first_cpu=cpu;
            else if(s.last_cpu!=cpu) ++s.migrations;
            s.last_cpu=cpu;++s.wakeups;
            if(action==WAIT_OBJECT_0+1) {
                quiet();
                CHECK(out.client->Stop());out.started=false;
                CHECK(out.client->Reset()); ResetEvent(out.wake.h);
                ++s.flushes;
                CHECK(prime(out));CHECK(out.start());lastOut=qpc();
            }else if(action==WAIT_OBJECT_0+2) CHECK(receive(in));
            else if(action==WAIT_OBJECT_0+3) {CHECK(present(out)); lastOut=qpc();}
            else return action==WAIT_TIMEOUT?streamStall:E_UNEXPECTED;
            auto now=qpc();
            if(now-std::max(began,s.capture_last_qpc.load())>s.freq*3/4 || now-lastOut>s.freq*3/4)
                return streamStall;
        }
    }
    static DWORD WINAPI threadProc(void* raw) noexcept {
        auto d=static_cast<Device*>(raw);
        HRESULT hr=E_FAIL;
        try{hr=d->run();}catch(...){hr=E_FAIL;}
        d->s.error=hr;d->s.active=0;d->mix.muted=1;d->s.muted=1;
        if(d->queue)d->queue->stop();
        SetEvent(d->ready.h);
        return 0;
    }
};
} // namespace


// ABI boundary. Caller guarantees a single worker, joins it before destruction,
// and reads final counters after stop. No pointers into a ring ever escape.
EXPORT const char* sb_names(){return names;}
EXPORT u32 sb_queue_count(){return sizeof(sb33::QueueStats)/8;}
EXPORT Device* sb_create(const wchar_t* out,const wchar_t* in,Config* config,Mix* mix) {
    if(!out || !in || !config || !mix || !mix->valid())return nullptr;
    auto c=*config;
    if(c.mode<0 || c.mode>2 || c.frames<1 || c.frames>4096 || c.period<0 ||
       c.period>int(MAXFR) || c.ideal>=64 || c.pin>=64 || c.target<=0 ||
       c.routing<0 || c.routing>4 || c.out_route<0 || c.out_route>4)return nullptr;
    try {
        auto d=std::make_unique<Device>(c,out,in,*mix);
        if(!d->ready.h || !d->stop.h || !d->mute.h || (d->queue && d->queue->fault()))return nullptr;
        return d.release();
    }catch(...){return nullptr;}
}
EXPORT HRESULT sb_start(Device* d){
    if(!d || d->thread) return E_INVALIDARG;
    d->thread=CreateThread(nullptr,0,&Device::threadProc,d,0,nullptr);
    if(!d->thread) return HRESULT_FROM_WIN32(GetLastError());
    if(WaitForSingleObject(d->ready.h,5000)!=WAIT_OBJECT_0) return streamStall;
    return d->s.active?S_OK:HRESULT(d->s.error.load());
}
EXPORT int sb_pull(Device* d,int16_t* pcmOut,u32 n,u32 timeout){
    if(!d || !d->queue || !pcmOut || timeout>1000 || n!=u32(d->c.frames)) return -1;
    return d->queue->pull(pcmOut,n,timeout);
}
EXPORT int sb_push(Device* d,const int16_t* pcmIn,u32 n){
    if(!d || !d->queue || !pcmIn || n!=u32(d->c.frames))return 0;
    return d->queue->push(pcmIn,n)?1:0;
}
EXPORT int sb_mix(Device* d,Mix* m){
    if(!d || !m || !m->valid() || (!m->muted && !d->s.active))return 0;
    bool flush=!d->mix.muted && m->muted;
    d->mix.set(*m);d->s.muted=!!m->muted;
    if(flush) SetEvent(d->mute.h);
    return 1;
}
EXPORT int sb_status(Device* d,i64* values,u32 count,i64* queue,u32 qcount,i64* hist,u32 len){
#define ONE(x) +1
    constexpr u32 fields=0 DEVICE_FIELDS(ONE);
#undef ONE
    if(!d || !values || count!=fields || !queue || qcount!=sizeof(sb33::QueueStats)/8 ||
       (hist && len!=N*6))return 0;
    if(d->thread){
        FILETIME a{},b{},k{},u{};
        if(GetThreadTimes(d->thread,&a,&b,&k,&u)) d->s.dev_cpu_100ns=
            (i64(k.dwHighDateTime)<<32)+k.dwLowDateTime+(i64(u.dwHighDateTime)<<32)+u.dwLowDateTime;
    }
#define READ(n) *values++=d->s.n.load();
    DEVICE_FIELDS(READ)
#undef READ
    auto q=d->queue?d->queue->stats():sb33::QueueStats{};
    std::memcpy(queue,&q,sizeof(q));
    if(hist) {
        auto& s=d->s;
        for(auto row:{&s.captureIntervals,&s.renderIntervals,&s.captureJitter,&s.renderJitter,&s.age,&s.presentation})
            for(auto& item:*row)*hist++=item.load();
    }
    return 1;
}
EXPORT int sb_stop(Device* d){
    if(!d)return 0;
    d->mix.muted=1;d->s.muted=1;
    SetEvent(d->stop.h);
    if(d->queue)d->queue->stop();
    return !d->thread || WaitForSingleObject(d->thread,3000)==WAIT_OBJECT_0;
}
EXPORT void sb_free(Device* d){
    if(d && (!d->thread || WaitForSingleObject(d->thread,0)==WAIT_OBJECT_0))delete d;
}

// Authorized format inspection only. Never initialize or start a stream here.
EXPORT HRESULT sb_caps(const wchar_t* id,int input,i64* a,u32 count) {
    if(!a || count!=16+6*4*2)return E_INVALIDARG;
    Apartment apt;if(apt.hr!=RPC_E_CHANGED_MODE) CHECK(apt.hr);
    ComPtr<IAudioClient> client;CHECK(activate(id,!!input,&client));
    WAVEFORMATEX* mix=nullptr;
    CHECK(client->GetMixFormat(&mix));
    a[0]=mix->nSamplesPerSec;a[1]=mix->nChannels;a[2]=mix->wBitsPerSample;a[3]=mix->wFormatTag;
    if(mix->wFormatTag==WAVE_FORMAT_EXTENSIBLE && mix->cbSize>=22)
        a[3]=reinterpret_cast<WAVEFORMATEXTENSIBLE*>(mix)->SubFormat.Data1;
    ComPtr<IAudioClient3> c3;
    auto status=client.As(&c3);
    for(int idx=0;idx<2;++idx) {
        auto fmt=pcm();
        u32 def=0,base=0,lo=0,hi=0;
        auto hr=SUCCEEDED(status)?c3->GetSharedModeEnginePeriod(idx?&fmt:mix,&def,&base,&lo,&hi):status;
        i64* p=a+6+idx*5;p[0]=hr;p[1]=def;p[2]=base;p[3]=lo;p[4]=hi;
    }
    CoTaskMemFree(mix);
    CHECK(client->GetDevicePeriod(&a[4],&a[5]));
    auto p=a+16;
    for(u32 hz:{32000u,44100u,48000u,88200u,96000u,192000u})
        for(auto fmt:{pcm(hz),pcm(hz,24),pcm(hz,32),pcm(hz,32,3)}){
            WAVEFORMATEX* closest=nullptr;
            *p++=client->IsFormatSupported(AUDCLNT_SHAREMODE_SHARED,&fmt,&closest);
            if(closest)CoTaskMemFree(closest);
            *p++=client->IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE,&fmt,nullptr);
        }
    return S_OK;
}
