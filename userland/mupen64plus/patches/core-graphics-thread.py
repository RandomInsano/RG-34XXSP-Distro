#!/usr/bin/env python3
"""Mupen64Plus core: draw on a CPU core of its own, beside the game, as the N64 did.

Off unless Core[GraphicsThread] says how long, in microseconds, the game should believe that drawing a picture takes; 8500
works well. The game gets its "RSP is done" at once and the "RDP is done" after that time, and only then does it have to wait for
the graphics plugin, if that is still busy. Too long a time makes games skip pictures. Only for GLideN64 with
ThreadedVideo=True: its OpenGL calls must not come from two threads in turn.

The plugin works on copies of the registers and of the RSP's memory, so the game can't disturb it. Every other call into the
plugin waits for the list first. Not ReadScreen: the plugin's own thread calls that, for screenshots.
Save states: saving waits for the list too, and leaves the event queue as the core always had it, so states can be exchanged with
a core that doesn't draw this way. Lists that never end (a few games; the RSP then waits for the CPU) are continued the
old way, and the game stays that way until it is started again.     usage: core-graphics-thread.py core/src"""
import sys
S = sys.argv[1] + '/'
def edit(name, *pairs):
	s = open(S + name).read()
	if 'graphics thread' in s: return
	for old, new in pairs:
		assert s.count(old) == 1, (name, s.count(old), old)
		s = s.replace(old, new)
	open(S + name, 'w').write(s + '/* RG34XXSP: graphics thread */\n')

edit('plugin/plugin.h', ('extern rsp_plugin_functions rsp;\n', '''extern rsp_plugin_functions rsp;

/* lists drawn on their own thread; without Core[GraphicsThread] these do nothing */
void gfx_thread_offer(int yes);	/* the next list may go to the thread */
unsigned int gfx_thread_ticks(void);	/* time until its DP_INT, or 0: the thread has no list */
int gfx_thread_finish(void);	/* at DP_INT. -1: not from a list, 0: list without full sync, 1: with, 2: it goes on */
void gfx_thread_settle(void);	/* before states are saved or loaded, and before resets */
'''))

edit('plugin/plugin.c', ('\nstatic m64p_error plugin_start_gfx(void)\n', '''
/* ---- lists drawn on their own thread ---- */
#define SP_ENDED (SP_STATUS_TASKDONE | SP_STATUS_BROKE | SP_STATUS_HALT)
#define SP_SIGNALS 0x7f80
static gfx_plugin_functions l_gfx;	/* the plugin itself; gfx has the wrappers */
static struct { unsigned int mi, sp, dpc[DPC_REGS_COUNT], vi[VI_REGS_COUNT]; } l_regs;	/* what the plugin sees */
static uint32_t l_spmem[SP_MEM_SIZE / 4];
static pthread_t l_thread;
static pthread_mutex_t l_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t l_cond = PTHREAD_COND_INITIALIZER;
static int l_run, l_quit;	/* under the mutex */
/* the rest is only for the emulator's thread */
static unsigned int l_ticks, l_origin, l_sp_before;
static int l_started, l_offered;
static int l_active;	/* the thread may be at work */
static int l_unresolved;	/* the game was not told yet that the list is done */
static int l_full_sync, l_endless;	/* about the last list */

static void regs_in(void)
{
    l_regs.mi = g_dev.mi.regs[MI_INTR_REG];
    l_regs.sp = l_sp_before = g_dev.sp.regs[SP_STATUS_REG];
    memcpy(l_regs.dpc, g_dev.dp.dpc_regs, sizeof(l_regs.dpc));
    memcpy(l_regs.vi, g_dev.vi.regs, sizeof(l_regs.vi));
}

static void regs_out(void)
{
    g_dev.mi.regs[MI_INTR_REG] = l_regs.mi;
    g_dev.sp.regs[SP_STATUS_REG] = l_regs.sp;
    memcpy(g_dev.dp.dpc_regs, l_regs.dpc, sizeof(l_regs.dpc));
}

static void list_in(void)
{
    regs_in();
    l_regs.mi &= ~MI_INTR_DP;
    l_regs.sp |= SP_ENDED;
}

/* how did it end; and the signals it gave */
static void list_out(void)
{
    const unsigned int changed = (l_regs.sp ^ l_sp_before) & SP_SIGNALS;
    g_dev.sp.regs[SP_STATUS_REG] = (g_dev.sp.regs[SP_STATUS_REG] & ~changed) | (l_regs.sp & changed);
    l_full_sync = (l_regs.mi & MI_INTR_DP) != 0;
    l_endless = (l_regs.sp & SP_STATUS_HALT) == 0;
}

static void* gfx_thread_main(void* arg)
{
    (void)arg;
    pthread_mutex_lock(&l_mutex);
    for (;;)
    {
        while (!l_run && !l_quit)
            pthread_cond_wait(&l_cond, &l_mutex);
        if (!l_run)
            break;
        pthread_mutex_unlock(&l_mutex);
        l_gfx.processDList();
        pthread_mutex_lock(&l_mutex);
        l_run = 0;
        pthread_cond_broadcast(&l_cond);
    }
    pthread_mutex_unlock(&l_mutex);
    return NULL;
}

static void gfx_thread_join(void)
{
    if (!l_active)
        return;
    pthread_mutex_lock(&l_mutex);
    while (l_run)
        pthread_cond_wait(&l_cond, &l_mutex);
    pthread_mutex_unlock(&l_mutex);
    l_active = 0;
    list_out();
}

void gfx_thread_offer(int yes) { l_offered = yes; }
unsigned int gfx_thread_ticks(void) { return l_active ? l_ticks : 0; }

int gfx_thread_finish(void)
{
    gfx_thread_join();
    if (!l_unresolved)
        return -1;
    if (l_endless)
    {
        if (l_ticks != 0)
        {
            DebugMessage(M64MSG_WARNING, "This game has graphics lists that don't end by themselves. GraphicsThread is off for it.");
            l_ticks = 0;
        }
        list_in();
        l_gfx.processDList();
        list_out();
        if (l_endless)
            return 2;
    }
    l_unresolved = 0;
    protect_framebuffers(&g_dev.dp.fb);
    return l_full_sync;
}

void gfx_thread_settle(void)
{
    struct cp0* const cp0 = &g_dev.r4300.cp0;

    if (!l_unresolved)
        return;
    gfx_thread_join();
    if (!l_full_sync || l_endless)
    {
        /* only this thread knows that this event means nothing */
        remove_event(&cp0->q, DP_INT);
        *r4300_cp0_next_interrupt(cp0) = (cp0->q.first != NULL) ? cp0->q.first->data.count : 0;
        *r4300_cp0_cycle_count(cp0) = (cp0->q.first != NULL) ? r4300_cp0_regs(cp0)[CP0_COUNT_REG] - cp0->q.first->data.count : 0;
    }
    l_unresolved = 0;
    protect_framebuffers(&g_dev.dp.fb);
}

#define WRAPPED(call) do { gfx_thread_join(); regs_in(); call; regs_out(); } while (0)
static void CALL w_processDList(void)
{
    if ((l_ticks != 0 || l_unresolved) && get_event(&g_dev.r4300.cp0.q, DP_INT))
    {
        /* the game doesn't wait for the end of the last list */
        remove_event(&g_dev.r4300.cp0.q, DP_INT);
        if (gfx_thread_finish() % 2 != 0)
            signal_rcp_interrupt(&g_dev.mi, MI_INTR_DP);
        l_unresolved = 0;
    }
    gfx_thread_join();
    memcpy(l_spmem, g_dev.sp.mem, sizeof(l_spmem));
    if (l_ticks != 0 && l_offered && !l_started)
        l_started = pthread_create(&l_thread, NULL, gfx_thread_main, NULL) == 0;
    if (l_ticks == 0 || !l_offered || !l_started)
    {
        WRAPPED(l_gfx.processDList());
        return;
    }
    list_in();
    l_active = l_unresolved = 1;
    pthread_mutex_lock(&l_mutex);
    l_run = 1;
    pthread_cond_broadcast(&l_cond);
    pthread_mutex_unlock(&l_mutex);
}
static void CALL w_processRDPList(void)
{
    gfx_thread_join();
    memcpy(l_spmem, g_dev.sp.mem, sizeof(l_spmem));
    WRAPPED(l_gfx.processRDPList());
}
static void CALL w_showCFB(void) { WRAPPED(l_gfx.showCFB()); }
static void CALL w_viStatusChanged(void) { WRAPPED(l_gfx.viStatusChanged()); }
static void CALL w_viWidthChanged(void) { WRAPPED(l_gfx.viWidthChanged()); }
static void CALL w_moveScreen(int x, int y) { WRAPPED(l_gfx.moveScreen(x, y)); }
static void CALL w_changeWindow(void) { WRAPPED(l_gfx.changeWindow()); }
static void CALL w_resizeVideoOutput(int w, int h) { WRAPPED(l_gfx.resizeVideoOutput(w, h)); }
static void CALL w_fBRead(unsigned int a) { WRAPPED(l_gfx.fBRead(a)); }
static void CALL w_fBWrite(unsigned int a, unsigned int n) { WRAPPED(l_gfx.fBWrite(a, n)); }
static void CALL w_fBGetFrameBufferInfo(void* p) { WRAPPED(l_gfx.fBGetFrameBufferInfo(p)); }
static void CALL w_updateScreen(void)
{
    const unsigned int origin = g_dev.vi.regs[VI_ORIGIN_REG];
    /* Nothing new to show, and drawing goes on: don't wait for it. */
    if (l_active && origin == l_origin)
        return;
    l_origin = origin;
    WRAPPED(l_gfx.updateScreen());
}
static int CALL w_romOpen(void)
{
    regs_in();
    l_origin = ~0u;
    return l_gfx.romOpen();
}
static void CALL w_romClosed(void)
{
    gfx_thread_join();
    if (l_started)
    {
        pthread_mutex_lock(&l_mutex);
        l_quit = 1;
        pthread_cond_broadcast(&l_cond);
        pthread_mutex_unlock(&l_mutex);
        pthread_join(l_thread, NULL);
        l_started = l_quit = 0;
    }
    l_unresolved = 0;
    l_gfx.romClosed();
}

static void gfx_thread_setup(void)
{
    const char* name = "";
    m64p_handle video = NULL;
    const int us = ConfigGetParamInt(g_CoreConfig, "GraphicsThread");

    if (gfx.processDList == w_processDList)
        gfx = l_gfx;	/* the last game had it */
    l_ticks = 0;
    if (us <= 0)
        return;
    (*gfx.getVersion)(NULL, NULL, NULL, &name, NULL);
    if (name == NULL || strstr(name, "GLideN64") == NULL
     || ConfigOpenSection("Video-GLideN64", &video) != M64ERR_SUCCESS || !ConfigGetParamBool(video, "ThreadedVideo"))
    {
        DebugMessage(M64MSG_WARNING, "GraphicsThread needs GLideN64 with ThreadedVideo=True: not used.");
        return;
    }
    l_ticks = (us > 100000 ? 100000 : us) * 46.875;	/* the N64's counter: 46.875 MHz */
    l_active = l_unresolved = l_full_sync = l_endless = l_offered = 0;

    gfx_info.DMEM = (unsigned char*)l_spmem;
    gfx_info.IMEM = (unsigned char*)l_spmem + 0x1000;
    gfx_info.MI_INTR_REG = &l_regs.mi;
    gfx_info.SP_STATUS_REG = &l_regs.sp;
#define DPC(r) gfx_info.r = &l_regs.dpc[r];
    DPC(DPC_START_REG) DPC(DPC_END_REG) DPC(DPC_CURRENT_REG) DPC(DPC_STATUS_REG)
    DPC(DPC_CLOCK_REG) DPC(DPC_BUFBUSY_REG) DPC(DPC_PIPEBUSY_REG) DPC(DPC_TMEM_REG)
#undef DPC
#define VI(field) gfx_info.field = l_regs.vi + (gfx_info.field - (unsigned int*)g_dev.vi.regs);
    VI(VI_STATUS_REG) VI(VI_ORIGIN_REG) VI(VI_WIDTH_REG) VI(VI_INTR_REG) VI(VI_V_CURRENT_LINE_REG) VI(VI_TIMING_REG) VI(VI_V_SYNC_REG)
    VI(VI_H_SYNC_REG) VI(VI_LEAP_REG) VI(VI_H_START_REG) VI(VI_V_START_REG) VI(VI_V_BURST_REG) VI(VI_X_SCALE_REG) VI(VI_Y_SCALE_REG)
#undef VI
    regs_in();

    l_gfx = gfx;
    gfx.processDList = w_processDList; gfx.processRDPList = w_processRDPList; gfx.showCFB = w_showCFB;
    gfx.viStatusChanged = w_viStatusChanged; gfx.viWidthChanged = w_viWidthChanged; gfx.moveScreen = w_moveScreen;
    gfx.changeWindow = w_changeWindow; gfx.resizeVideoOutput = w_resizeVideoOutput; gfx.updateScreen = w_updateScreen;
    gfx.fBRead = w_fBRead; gfx.fBWrite = w_fBWrite; gfx.fBGetFrameBufferInfo = w_fBGetFrameBufferInfo;
    gfx.romOpen = w_romOpen; gfx.romClosed = w_romClosed;
    DebugMessage(M64MSG_INFO, "Drawing on its own thread, for the game %i microseconds long.", us);
}

static m64p_error plugin_start_gfx(void)
'''),
	('#include "device/memory/memory.h"\n', '#include <pthread.h>\n#define M64P_CORE_PROTOTYPES 1\n#include "api/m64p_config.h"\n#include "device/device.h"\n#include "device/memory/memory.h"\n#include "device/r4300/interrupt.h"\n'),
	('    /* call the audio plugin */\n    if (!gfx.initiateGFX(gfx_info))\n', '    gfx_thread_setup();\n\n    /* call the video plugin */\n    if (!gfx.initiateGFX(gfx_info))\n'))

edit('main/main.c', ('    ConfigSetDefaultInt(g_CoreConfig, "SiDmaDuration", -1,', '''    ConfigSetDefaultInt(g_CoreConfig, "GraphicsThread", 0, "Draw on a CPU core of its own, beside the game: how long drawing takes for the game, in microseconds (8500 works well). 0: off. Only for GLideN64 with ThreadedVideo");
    ConfigSetDefaultInt(g_CoreConfig, "SiDmaDuration", -1,'''))

edit('device/rcp/rsp/rsp_core.c', ('''        timed_section_start(TIMED_SECTION_GFX);
#endif
        rsp.doRspCycles(0xffffffff);
''', '''        timed_section_start(TIMED_SECTION_GFX);
#endif
        gfx_thread_offer(1);
        rsp.doRspCycles(0xffffffff);
        gfx_thread_offer(0);
'''), ('''        new_frame();

        if (sp->mi->regs''', '''        new_frame();

        if (gfx_thread_ticks() != 0)
        {
            cp0_update_count(sp->mi->r4300);
            add_interrupt_event(&sp->mi->r4300->cp0, DP_INT, gfx_thread_ticks());
        }
        else if (sp->mi->regs'''), ('''        sp_delay_time = 1000;

        protect_framebuffers(&sp->dp->fb);
''', '''        sp_delay_time = 1000;

        if (gfx_thread_ticks() == 0)
            protect_framebuffers(&sp->dp->fb);
'''))

edit('device/rcp/rdp/rdp_core.c', ('#include "rdp_core.h"\n', '#include "rdp_core.h"\n\n#include "device/r4300/r4300_core.h"\n'), ('''    struct rdp_core* dp = (struct rdp_core*)opaque;

    raise_rcp_interrupt(dp->mi, MI_INTR_DP);
''', '''    struct rdp_core* dp = (struct rdp_core*)opaque;

    switch (gfx_thread_finish())
    {
    case 0:	/* the picture goes on in the next list */
        return;
    case 1:
        if (dp->dpc_regs[DPC_STATUS_REG] & DPC_STATUS_FREEZE)
        {
            dp->do_on_unfreeze |= DELAY_DP_INT;
            return;
        }
        break;
    case 2:
        cp0_update_count(dp->mi->r4300);
        add_interrupt_event(&dp->mi->r4300->cp0, DP_INT, 1000);
        return;
    }
    raise_rcp_interrupt(dp->mi, MI_INTR_DP);
'''))

edit('device/r4300/interrupt.c', ('#include "main/savestates.h"\n', '#include "main/savestates.h"\n#include "plugin/plugin.h"\n'),
	('            savestates_load();\n', '            gfx_thread_settle();\n            savestates_load();\n'),
	('            savestates_save();\n', '            gfx_thread_settle();\n            savestates_save();\n'),
	('    reset_pif(&dev->pif, 1);\n', '    gfx_thread_settle();\n    reset_pif(&dev->pif, 1);\n'),
	('    poweron_device(dev);\n', '    gfx_thread_settle();\n    poweron_device(dev);\n'))
