"""Unrolled Thumb probes. Each independent assertion targets a named address interval."""
import struct

def bits(x):
    return int.from_bytes(struct.pack("<f",x),"little")

def integer():
    yield "alu_chain", "movs r0,#1\n" + "adds r0,r0,#3\n"*8, 25
    yield "alu_independent", """
 movs r0,#4
 movs r1,#5
 movs r2,#6
 movs r3,#7
 add.w r0,#1
 add.w r1,#2
 add.w r2,#3
 add.w r3,#4
 add r0,r1
 add r0,r2
 add r0,r3""", 32
    yield "mixed_width", "movs r0,#2\nadd.w r0,#257\nsubs r0,#4",255
    yield "shifted_operand", "movs r0,#5\nadd.w r0,r0,r0,lsl #3",45
    yield "carry_flag_consumer", "movs r0,#0\ncmp r0,#0\nadc r0,r0,r0",1
    yield "rotate_right", "movs r0,#1\nror r0,r0,#4",1<<28
    yield "mul", "movs r0,#13\nmul r0,r0,r0",169
    yield "mla", "movs r0,#13\nmla r0,r0,r0,r0",182
    yield "udiv", "movw r0,#1715\nmovs r1,#7\nudiv r0,r0,r1",245
    yield "sdiv", "movs r0,#20\nrsbs r0,r0,#0\nmovs r1,#3\nsdiv r0,r0,r1",-6
    yield "clz", "movs r0,#16\nclz r0,r0",27
    yield "rbit", "movs r0,#3\nrbit r0,r0",0xc0000000
    yield "smlad", "movw r0,#2\nmovt r0,#3\nmovs r1,#4\nsmlad r0,r0,r0,r1",17
    yield "sadd16", "movw r0,#1\nmovt r0,#2\nsadd16 r0,r0,r0",0x40002
    yield "signed_sat", "movw r0,#511\nssat r0,#8,r0",127
    yield "unsigned_sat", "movs r0,#1\nrsbs r0,#0\nusat r0,#7,r0",0
    yield "sticky_q", "mov r0,#0x40000000\nqadd r0,r0,r0\nmrs r0,apsr\nubfx r0,r0,#27,#1",1
    yield "loop_count", "movs r0,#0\n1: adds r0,#1\ncmp r0,#10\nbne 1b",10
    yield "alternating_branch", """
 movs r0,#0
 movs r1,#12
1: tst r1,#1
 beq 2f
 adds r0,#7
2: subs r1,#1
 bne 1b
""",42
    yield "cbz", "movs r0,#0\ncbz r0,1f\nmovs r0,#22\n1: adds r0,#2",2
    yield "bl_return", "bl 1f\nb 2f\n1: movs r0,#7\nbx lr\n2: adds r0,#1",8
    yield "it_true", "movs r0,#1\ncmp r0,#1\nit eq\naddeq r0,#4",5
    yield "it_false", "movs r0,#9\ncmp r0,#8\nit eq\naddeq r0,#4",9
    yield "ite_signed", "movs r0,#3\ncmp r0,#4\nite ge\nmovge r0,#2\nmovlt r0,#7",7
    yield "ite_unsigned", "mov r0,#-1\ncmp r0,#4\nite hi\nmovhi r0,#9\nmovls r0,#2",9
    yield "itet_carry", "movs r0,#1\ncmp r0,#2\nitet lo\naddlo r0,#1\naddhs r0,#4\naddlo r0,#2",4
    yield "ittee_zero", "movs r0,#0\ncmp r0,#0\nittee eq\naddeq r0,#1\naddeq r0,#2\naddne r0,#4\naddne r0,#8",3
    yield "overflow_condition", "mov r0,#0x40000000\nadds r0,r0,r0\nite vs\nmovvs r0,#1\nmovvc r0,#9",1
    yield "it_flags_last", "movs r0,#2\ncmp r0,#2\nit eq\nsubseq r0,#2\nit eq\nmoveq r0,#4",4
    yield "it_predicated_store", """
 mov r1,#0x20000000
 movs r0,#3
 str r0,[r1]
 movs r0,#8
 cmp r0,#7
 it eq
 streq r0,[r1]
 ldr r0,[r1]""",3

def fp():
    init="vmov.f32 s0,#1.0\nvmov.f32 s1,#2.0\nvmov.f32 s2,#3.0\nvmov.f32 s3,#4.0\n"
    tests=[
      ("fp_multiply_chain","vmul.f32 s0,s0,s1\n"*4,16.),
      ("fp_multiply_independent","vmul.f32 s0,s0,s1\nvmul.f32 s2,s2,s1\nvmul.f32 s3,s3,s1\nvmul.f32 s4,s1,s1\nvadd.f32 s0,s0,s2\nvadd.f32 s0,s0,s3\nvadd.f32 s0,s0,s4",20.),
      ("fp_add_chain","vadd.f32 s0,s0,s1\n"*8,17.),
      ("fp_accumulator","vmla.f32 s0,s1,s2",7.),
      ("fp_fused","vfma.f32 s0,s2,s3",13.),
      ("fp_divide","vdiv.f32 s0,s1,s3",.5),
      ("fp_sqrt","vsqrt.f32 s0,s3",2.),
      ("fp_minnm","vminnm.f32 s0,s1,s2",2.),
      ("fp_maxnm","vmaxnm.f32 s0,s1,s2",3.),
      ("fp_select_eq","cmp r0,r0\nvseleq.f32 s0,s1,s2",2.),
      ("fp_select_gt_else","cmp r0,r0\nvselgt.f32 s0,s1,s2",3.),
      ("fp_compare_fpscr","vcmp.f32 s2,s1\nvmrs apsr_nzcv,fpscr\nvselgt.f32 s0,s1,s2",2.),
      ("double_mul","vmov.f64 d1,#2.0\nvmul.f64 d0,d1,d1\nvcvt.f32.f64 s0,d0",4.),
      ("double_alias","vmov.f64 d0,#2.0\nvmov.f32 s0,s1",2.),
      ("fp_nan_number","ldr r0,=0x7fc00000\nvmov s0,r0\nvminnm.f32 s0,s0,s1",2.),
      ("fp_negative_zero","mov r0,#0\nvmov s0,r0\nvneg.f32 s2,s0\nvminnm.f32 s0,s2,s0",-0.),
    ]
    for name,body,expected in tests:
        yield name, init+body+"\nvmov r0,s0",bits(expected)
    yield "convert_signed",init+"vcvt.s32.f32 s0,s3\nvmov r0,s0",4
    yield "convert_unsigned", "movs r0,#13\nvmov s0,r0\nvcvt.f32.u32 s0,s0\nvmov r0,s0",bits(13.)
    yield "fp_stack",init+"vpush {s0-s3}\nvmov.f32 s0,#8.0\nvpop {s0-s3}\nvmov r0,s0",bits(1.)

def memory():
    for region,base in (("DTCM",0x20000000),("AXI",0x24000000),("SRAM1",0x30000000),
                        ("SRAM2",0x30020000),("SRAM3",0x30040000),("SRAM4",0x38000000),
                        ("Backup",0x38800000),("SDRAM",0xc0000000)):
        yield "load_use_"+region,f"ldr r1,={base:#x}\nmovs r0,#19\nstr r0,[r1]\nldr r2,[r1]\nadd r0,r2,#3",22
    yield "flash_literal", "ldr r0,=0x35f2a912",0x35f2a912
    yield "itcm_code", "ldr r1,=in_itcm\nblx r1",51
    yield "qspi_code", "ldr r1,=in_qspi\nblx r1",87
    yield "stack", "movs r0,#9\nmovs r1,#11\npush {r0,r1}\npop {r2,r3}\nadds r0,r2,r3",20
    yield "multiple_copy", "mov r4,#0x24000000\nmovs r0,#6\nmovs r1,#8\nstm r4,{r0,r1}\nldm r4!,{r2,r3}\nadds r0,r2,r3",14
    for offset in [1,30]:
        yield "unaligned_"+str(offset), f"mov r1,#0x24000000\nmovs r0,#63\nstr r0,[r1,#{offset}]\nldr r0,[r1,#{offset}]",63
    yield "subword","mov r1,#0x24000000\nmovs r0,#255\nstrh r0,[r1]\nldrsb r0,[r1]",-1
    yield "barriers","mov r1,#0x24000000\nmovs r0,#17\nstr r0,[r1]\ndmb\ndsb\nisb\nldr r0,[r1]",17
    yield "exclusive_success", "mov r1,#0x20000000\nldrex r2,[r1]\nstrex r0,r2,[r1]",0
    yield "exclusive_clear", "mov r1,#0x20000000\nldrex r2,[r1]\nclrex\nstrex r0,r2,[r1]",1
    for name,stride,count in (("cache_sized",32,512),("cache_large",32,768),("cache_conflicts",4096,6)):
        yield name, f"""mov r1,#0x24000000
 movw r2,#{count}
1: str r2,[r1]
 add.w r1,r1,#{stride}
 subs r2,#1
 bne 1b
 mov r1,#0x24000000
 ldr r0,[r1]""",count
    for name,stride in [("sequential",4),("row",2048),("bank",0x1000000)]:
        yield "sdram_"+name, f"""mov r1,#0xc0000000
 movs r2,#4
1: str r2,[r1]
 add.w r1,r1,#{stride}
 subs r2,#1
 bne 1b
 mov r1,#0xc0000000
 ldr r0,[r1]""",4
    yield "sdram_permuted","mov r1,#0xc0000000\nmovs r0,#0\n"+"".join(
        f"ldr r2,[r1,#{i*4}]\nadd r0,r2\n" for i in [2,0,3,1]),10



handlers="""
.thumb_func
handler_svc:
 add r7,#1
 cmp r6,#0
 beq 8f
 ldr r1,=0xe000ed04
 mov r0,#0x10000000
 str r0,[r1]
 dsb
 isb
 nop
 lsl r7,r7,#4
8:
 bx lr
.thumb_func
handler_pend:
 ldr r8,[sp,#24]
 ldr r9,[sp,#28]
 add r7,#4
 bx lr
.thumb_func
handler_tick:
 vmov.f32 s0,#2.0
 add r7,#8
 bx lr
.thumb_func
handler_fault:
 mrs r7,ipsr
 ldr r0,[sp,#24]
 adds r0,#2
 str r0,[sp,#24]
 bx lr
.ltorg
"""

def system():
    yield "svc_return","movs r7,#0\nmovs r6,#0\nsvc #0\nmov r0,r7",1
    yield "nested_pendsv","""
 ldr r1,=0xe000ed1f
 movs r0,#0xc0
 strb r0,[r1]
 movs r7,#0
 movs r6,#1
 svc #1
 mov r0,r7
""",80
    yield "masked_pending_fpi","""
 cpsid i
 movs r7,#0
 ldr r1,=0xe000ed04
 mov r0,#0x14000000
 str r0,[r1]
 dsb
 isb
 mov r4,r7
 cpsie i
 isb
 nop
 orr r0,r7,r4,lsl #8
""",12
    yield "basepri", """
 movs r0,#0x80
 msr BASEPRI,r0
 mrs r0,BASEPRI
 movs r1,#0
 msr BASEPRI,r1
""",128
    yield "restore_apsr", """
 movs r6,#0
 movs r0,#3
 cmp r0,#4
 svc #1
 ite lt
 movlt r0,#1
 movge r0,#0
""",1
    yield "it_pending_request", """
 movs r7,#0
 ldr r1,=0xe000ed04
 mov r0,#0x10000000
 movs r2,#3
 cmp r2,#3
 ittet eq
 streq r0,[r1]
 addeq r2,#1
 addne r2,#20
 addeq r2,#2
 dsb
 isb
 orr r0,r2,r7,lsl #8
""",1030
    yield "cache_enable_readback", """
 ldr r1,=0xe000ed14
 ldr r0,[r1]
 orr r0,#0x20000
 str r0,[r1]
 dsb
 isb
 ldr r0,[r1]
 orr r0,#0x10000
 str r0,[r1]
 dsb
 isb
 ldr r0,[r1]
 ubfx r0,r0,#16,#2
""",3
    for offset,name in [(0x50,"ic_all"),(0x60,"dc_inv_sw"),(0x6c,"dc_clean_sw"),
                        (0x74,"dc_both_sw"),(0x70,"dc_both_addr")]:
        address=0x24000000 if offset==0x70 else 0
        yield name,f"""
 ldr r1,={0xe000ef00+offset:#x}
 mov r0,#{address}
 str r0,[r1]
 dsb
 isb
""",address
    yield "mpu_region","""
 ldr r1,=0xe000ed98
 movs r0,#3
 str r0,[r1]
 mov r0,#0x24000000
 str r0,[r1,#4]
 ldr r0,=0x03030025
 str r0,[r1,#8]
 dsb
 isb
 ldr r0,[r1,#8]
""",0x03030025

def fault():
    yield "undefined_fault","movs r7,#0\nudf #3\nmov r0,r7",3
    yield "usage_fault", """
 ldr r1,=0xe000ed24
 mov r0,#0x40000
 str r0,[r1]
 dsb
 isb
 movs r7,#0
 udf #7
 mov r0,r7
""",6
