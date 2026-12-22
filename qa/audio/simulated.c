// Standalone test of the production WinMM adapter against synthetic devices.
// Never link this simulator into the application or a Windows build.
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
typedef uint32_t u32;
typedef struct { uint8_t *data; u32 length, recorded; uintptr_t user; u32 flags, loops; void *next; uintptr_t reserved; } Header;
typedef void (*Callback)(void *,u32,uintptr_t,uintptr_t,uintptr_t);
typedef struct { Callback callback; unsigned prepared, queued, frames; Header *pending[4]; } Device;
static Device mic, cable;
static u32 reset_count, close_count, fault;

void set_fault(u32 code) { fault = code; }
u32 audio_verified(void) { return cable.frames; }
u32 audio_resets(void) { return reset_count; }
u32 audio_closes(void) { return close_count; }
u32 waveInMessage(void *mapper,u32 msg,u32 *default_id,u32 *flags) {
    assert((uintptr_t)mapper == UINT32_MAX && msg == 0x2015);
    *default_id = 1; *flags = 0;
    return fault == 1;
}
u32 waveInGetNumDevs(void) { return 2; }
u32 waveOutGetNumDevs(void) { return 2; }
static void caps(void *info, const char *name) {
    uint16_t *p = (uint16_t *)((uint8_t *)info + 8);
    for (int i=0; i < 31 && name[i]; i++) p[i] = name[i];
}
u32 waveInGetDevCapsW(uintptr_t id,void *info,u32 len) {
    assert(len == 80);
    caps(info, id == 0 ? "CABLE Output (VB-Audio Virtual Cable)" : "Default Mic");
    return 0;
}
u32 waveOutGetDevCapsW(uintptr_t id,void *info,u32 len) {
    assert(len == 84);
    int matched = (id==1 || (id==(uintptr_t)&cable && fault!=2));
    caps(info, matched ? "CABLE Input (VB-Audio Virtual Cable)" : "Speakers");
    return 0;
}
static u32 open_device(Device *dev,void **handle,u32 id,void *fmt,Callback cb,uintptr_t user,u32 flags) {
    uint16_t pcm[] = {1,1,16000,0,32000,0,2,16,0};
    assert(!memcmp(pcm,fmt,sizeof(pcm)) && user==0 && flags==0x30000 && id==1);
    dev->callback = cb; *handle = dev;
    return 0;
}
#define OPEN(side,dev) u32 wave##side##Open(void **h,u32 id,void *fmt,Callback cb,uintptr_t user,u32 flags) {return open_device(&dev,h,id,fmt,cb,user,flags);}
OPEN(In,mic)
OPEN(Out,cable)
#define BASIC(side) \
u32 wave##side##PrepareHeader(Device *d, Header *p,u32 len) { assert(len==sizeof(Header) && p->length==640); d->prepared++;return 0;} \
u32 wave##side##UnprepareHeader(Device *d, Header *p,u32 len) {assert(d->prepared && len==sizeof(Header));d->prepared--;return 0;} \
u32 wave##side##Close(Device *d){ assert(!d->prepared && !d->queued); close_count++;return 0;}
BASIC(In)
BASIC(Out)
u32 waveInAddBuffer(Device *d,Header *p,u32 len) {
    assert(d==&mic && d->prepared==4 && len==sizeof(Header) && d->queued < 4);
    d->pending[d->queued++] = p;
    return 0;
}
u32 waveInStart(Device *d){assert(d==&mic && d->queued==4);return 0;}
void generate_frame(void){
    assert(mic.queued==4);
    Header *p = mic.pending[0];
    memmove(mic.pending,mic.pending+1,3*sizeof(Header*));mic.queued--;
    p->recorded = mic.frames%5==0 ? 320 : 640;
    memset(p->data, ++mic.frames, p->recorded);
    mic.callback(&mic,0x3c0,0,(uintptr_t)p,0);
}
u32 waveOutWrite(Device *d,Header *p,u32 len){
    assert(d==&cable && d->prepared==4 && len==sizeof(Header) && p->length==640);
    u32 count=d->frames%5==0 ? 320 : 640;
    d->frames++;
    for (u32 i=0; i<p->length; i++) assert(p->data[i] == (i<count ? d->frames : 0));
    d->callback(d,0x3bd,0,(uintptr_t)p,0);
    return 0;
}
u32 waveInReset(Device *d){
    while(d->queued) d->callback(d,0x3c0,0,(uintptr_t)d->pending[--d->queued],0);
    reset_count++; return 0;
}
u32 waveOutReset(Device *d){reset_count++;return 0;}
