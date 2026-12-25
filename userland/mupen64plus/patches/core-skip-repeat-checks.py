#!/usr/bin/env python3
"""Skip repeated checks of unchanged N64 code in the recompiler ("new dynarec").

When a memory page may have changed, the recompiler compares each block of code on it with a saved copy before
running it again. Conker's Bad Fur Day remaps pages of code (TLB) thousands of times a second, and every call into a
remapped page compared the block again: 130-200 MB/s, about 90% of it unchanged since the last time.

Remapping does not change what is in memory, only writes do, and the recompiler already traps those on pages that hold
code. So: each 4K page of N64 memory gets a counter that goes up whenever the page goes from "writes not trapped"
(invalid_code=1) back to "trapped" (0). If a block's pages are trapped now and their counters have not moved since the
block last matched, nothing can have written to it, so it still matches.

Writes by the RSP plugin straight into RDRAM are not trapped; the recompiler already trusts clean pages despite that.
Build with -DCHECK_THE_SKIPS to compare anyway and report any skip that would have been wrong.

Usage: core-skip-repeat-checks.py .../new_dynarec/new_dynarec.c
"""
import sys

path = sys.argv[1]
text = open(path).read()
if 'code_gen[' in text:
    sys.exit(0)


def sub(old, new):
    global text
    assert text.count(old) == 1, (text.count(old), old)
    text = text.replace(old, new)


sub('u_int verify_dirty(struct ll_entry * head)\n{', r'''static u_int code_gen[2048]; // one per 4K page of RDRAM
#define CHECKED_SIZE 4096
static struct { const void *copy; const void *source; u_int length,gen1,gen2; } checked[CHECKED_SIZE];

// Page numbers here are addresses >>12, RAM pages 0x80000-0x807FF. 0 if not mapped
static u_int ram_page(u_int vpage)
{
  return (vpage<0x80000||vpage>=0xC0000)?g_dev.r4300.cp0.tlb.LUT_r[vpage]>>12:vpage;
}

// A mapped page without write access needs no trap of its own
static int writes_trapped(u_int vpage,u_int ppage)
{
  const char *inv=g_dev.r4300.cached_interp.invalid_code;
  return !inv[ppage]&&(!inv[vpage]||(vpage!=ppage&&!g_dev.r4300.cp0.tlb.LUT_w[vpage]));
}

// Call before (re)protecting a page: writes to it may have gone unnoticed until now
static void code_gen_protect(u_int vpage)
{
  u_int ppage=ram_page(vpage);
  if(ppage>=0x80000&&ppage<0x80800&&!writes_trapped(vpage,ppage)) code_gen[ppage-0x80000]++;
}

// Same as memcmp()!=0, but remembers blocks that matched
static int code_changed(const struct ll_entry *head, const void *source)
{
  uintptr_t offset=(uintptr_t)source-(uintptr_t)g_dev.rdram.dram;
  u_int vaddr=head->start;
  // Only cached RDRAM and TLB mapped addresses: writes to those are trapped
  if((vaddr>=0xA0000000&&vaddr<0xC0000000)||head->length==0||offset>=0x800000||offset+head->length>0x800000)
    return memcmp(source,head->copy,head->length);
  u_int p1=offset>>12,p2=(offset+head->length-1)>>12;
  u_int v1=vaddr>>12,v2=(vaddr+head->length-1)>>12;
  if(p2>p1+1) return memcmp(source,head->copy,head->length);
  u_int n=((uintptr_t)head->copy>>4)&(CHECKED_SIZE-1);
  if(checked[n].copy==head->copy&&checked[n].source==source&&checked[n].length==head->length
     &&checked[n].gen1==code_gen[p1]&&checked[n].gen2==code_gen[p2]
     &&writes_trapped(v1,p1+0x80000)&&writes_trapped(v2,p2+0x80000)) {
#ifdef CHECK_THE_SKIPS
    static u_int hits,wrong; hits++;
    if(memcmp(source,head->copy,head->length)) wrong++;
    if(hits%50000==0||(wrong&&wrong<20)) fprintf(stderr,"SKIPS %u wrong %u\n",hits,wrong);
#endif
    return 0;
  }
  if(memcmp(source,head->copy,head->length)) return 1;
  checked[n].copy=head->copy; checked[n].source=source; checked[n].length=head->length;
  checked[n].gen1=code_gen[p1]; checked[n].gen2=code_gen[p2];
  return 0;
}

u_int verify_dirty(struct ll_entry * head)
{''')
sub('  if(memcmp(source,head->copy,head->length))\n    return head->vaddr;', '  if(code_changed(head,source))\n    return head->vaddr;')

# get_dirty(): the protecting moves to its own function, and the counter goes up before the comparison
protect = '''          r4300->cached_interp.invalid_code[vaddr>>12]=0;
          r4300->new_dynarec_hot_state.memory_map[vaddr>>12]|=WRITE_PROTECT;
          if(vpage<2048) {
            if(r4300->cp0.tlb.LUT_r[vaddr>>12]) {
              r4300->cached_interp.invalid_code[r4300->cp0.tlb.LUT_r[vaddr>>12]>>12]=0;
              r4300->new_dynarec_hot_state.memory_map[r4300->cp0.tlb.LUT_r[vaddr>>12]>>12]|=WRITE_PROTECT;
            }
            restore_candidate[vpage>>3]|=1<<(vpage&7);
          }
          else restore_candidate[page>>3]|=1<<(page&7);
'''
sub('        if(verify_dirty(head)==0) {\n' + protect,
    '        code_gen_protect(vaddr>>12);\n        if(verify_dirty(head)==0) {\n          protect_page(r4300,vaddr,page,vpage);\n')
protect = ''.join(line[8:] + '\n' for line in protect.splitlines())
sub('static struct ll_entry *get_dirty(struct', 'static void protect_page(struct r4300_core* r4300,u_int vaddr,u_int page,u_int vpage)\n{\n' + protect + r'''}

#ifndef PASSES
#define PASSES 8
#endif

// Called by the check at the start of a block that may have changed. A block that keeps passing gets its page
// protected, so that the next checks are quick. Not at once: a page that holds both code and busy data would flip all the time.
u_int verify_dirty_stub(struct ll_entry * head)
{
  static unsigned char passes[2048];
  struct r4300_core* r4300 = &g_dev.r4300;
  u_int vaddr=head->vaddr;
  if(vaddr>=0xA0000000&&vaddr<0xC0000000) return verify_dirty(head);
  if(writes_trapped(vaddr>>12,ram_page(vaddr>>12))) return verify_dirty(head);
  if(++passes[(vaddr>>12)&2047]<PASSES) return verify_dirty(head);
  passes[(vaddr>>12)&2047]=0;
  code_gen_protect(vaddr>>12);
  u_int changed=verify_dirty(head);
  if(!changed) {
    u_int page=(vaddr^0x80000000)>>12,vpage=page; // As in get_dirty
    if(page>262143&&r4300->cp0.tlb.LUT_r[vaddr>>12]) {
      page=(r4300->cp0.tlb.LUT_r[vaddr>>12]^0x80000000)>>12;
      vpage&=2047;
    }
    if(page>2048) page=2048+(page&2047);
    if(vpage>2048) vpage=2048+(vpage&2047);
    protect_page(r4300,vaddr,page,vpage);
  }
  return changed;
}

static struct ll_entry *get_dirty(struct''')

# Loading a save state changes everything without touching invalid_code
sub('static void invalidate_all_pages(void)\n{\n  u_int page;\n', 'static void invalidate_all_pages(void)\n{\n  u_int page;\n  for(page=0;page<2048;page++) code_gen[page]++;\n')
sub('  for(i=start>>12;i<=(int)((start+slen*4-4)>>12);i++) {\n    g_dev', '  for(i=start>>12;i<=(int)((start+slen*4-4)>>12);i++) {\n    code_gen_protect(i);\n    g_dev')
# The saved copies go away with the emulator core
sub('  assert(copy_size==0);\n', '  assert(copy_size==0);\n  memset(checked,0,sizeof(checked));\n')
open(path, 'w').write(text)

path = path.replace('new_dynarec.c', 'arm64/linkage_arm64.S')
text = open(path).read()
sub('    bl     verify_dirty\n', '    bl     verify_dirty_stub\n')
open(path, 'w').write(text)
