// Where a program starts on arm64 Linux, for ci/build-here.sh. On Linux this comes with the C library's development
// package. It hands main to the C library; "weak" because a shared library has no main.
	.globl _start
	.type _start, %function
_start:
	mov x29, #0
	mov x30, #0
	mov x5, x0
	ldr x1, [sp]
	add x2, sp, #8
	mov x6, sp
	adrp x0, :got:main
	ldr x0, [x0, :got_lo12:main]
	mov x3, #0
	mov x4, #0
	bl __libc_start_main
	bl abort
	.weak main

	.data
	.globl __dso_handle
	.hidden __dso_handle
	.p2align 3
__dso_handle:
	.xword __dso_handle
	.section .note.GNU-stack,"",%progbits
