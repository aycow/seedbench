// Separate future lab image. No firmware upload, USB transport or device access here.
#include "daisy_seed.h"
#include "stm32h7xx.h"
using namespace daisy;
DaisySeed board;
struct Record { uint32_t id, seq, cycles, checksum; };
struct Manifest {
    uint32_t schema, idcode, cpuid, ccr, pll, pll2frac, rcc, fmc, sdtr, refresh, core;
};
volatile Manifest manifest;
volatile Record results[512];
volatile uint32_t published;
alignas(32) volatile uint32_t axi[256];
alignas(32) volatile uint32_t tcm[256] __attribute__((section(".dtcmram_bss")));
alignas(32) volatile uint32_t ext[256] DSY_SDRAM_BSS;
#ifdef GPIO_MARKER
GPIO marker;
#endif
static inline uint32_t stamp() {
    __asm volatile("" ::: "memory");
    uint32_t n = DWT->CYCCNT;
    __asm volatile("" ::: "memory");
    return n;
}
static void publish(uint32_t id,uint32_t ticks,uint32_t sum) {
    uint32_t n=published;
    if(n>=512) return;
    results[n].id=id; results[n].seq=n; results[n].cycles=ticks; results[n].checksum=sum;
    __DMB(); published=n+1;
}
static void memory(uint32_t id,volatile uint32_t* p) {
    for(unsigned i=0;i<256;i++) p[i]=i;
    __DSB();
    uint32_t sum=0, a=stamp();
    for(unsigned i=0;i<256;i++) sum+=p[i];
    uint32_t b=stamp();publish(id,b-a,sum);
}
static void kernels(){
    uint32_t a=stamp(), b=stamp();
    publish(0,b-a,0);
    uint32_t x=1,y=2;
    a=stamp();
    __asm volatile(".rept 64\n add.w %0,%0,#1\n .endr" : "+r"(x) :: "memory");
    b=stamp();publish(1,b-a,x);
    a=stamp();
    __asm volatile(".rept 32\n add.w %0,%0,#1\n add.w %1,%1,#1\n .endr" : "+&r"(x),"+r"(y) :: "memory");
    b=stamp();publish(2,b-a,x+y);
    float f=1.f;
    a=stamp();
    __asm volatile(".rept 64\n vadd.f32 %0,%0,%0\n .endr" : "+t"(f) :: "memory");
    b=stamp();publish(3,b-a,f>0);
    memory(4,tcm);memory(5,axi);
#ifdef QUALIFIED_SDRAM
    memory(6,ext);
#endif
}
void Audio(AudioHandle::InputBuffer in,AudioHandle::OutputBuffer out,size_t n){
#ifdef GPIO_MARKER
    marker.Write(true);
#endif
    uint32_t start=stamp();
    for(size_t c=0;c<2;c++)for(size_t i=0;i<n;i++)out[c][i]=0.0f*in[c][i];
    uint32_t end=stamp();
#ifdef GPIO_MARKER
    marker.Write(false);
#endif
    publish(7,end-start,n);
}
int main(){
    board.Init();
#ifdef CACHE_OFF
    SCB_DisableDCache(); SCB_DisableICache();
#endif
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
    if(DWT->CTRL & DWT_CTRL_NOCYCCNT_Msk)return 1;
    DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
    __DSB();__ISB();
    uint32_t first=stamp();
    for(unsigned i=0;i<64;i++)__NOP();
    if(stamp()==first)return 2;
    manifest.schema=1;manifest.idcode=DBGMCU->IDCODE;manifest.cpuid=SCB->CPUID;
    manifest.ccr=SCB->CCR;manifest.pll=RCC->PLLCKSELR;manifest.pll2frac=RCC->PLL2FRACR;
    manifest.rcc=RCC->D1CCIPR;manifest.fmc=FMC_Bank5_6_R->SDCR[0];
    manifest.sdtr=FMC_Bank5_6_R->SDTR[0];manifest.refresh=FMC_Bank5_6_R->SDRTR;
    manifest.core=SystemCoreClock;
    for(int i=0;i<32;i++) kernels();
#ifdef AUDIO_TEST
#ifdef GPIO_MARKER
    marker.Init(board.GetPin(0),GPIO::Mode::OUTPUT);
#endif
    board.StartAudio(Audio);
    // Record audio IRQ and DMA interference without a second writer to the buffer.
    while(published<512){for(unsigned i=0;i<256;i++)axi[i]+=1;}
    board.StopAudio();
#endif
    while(true)__WFI();
}

