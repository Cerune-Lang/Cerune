# cerune-asm-origins v1: UTF-8 byte ranges, end exclusive
# cerune-origin: synthetic
# target: x86_64-unknown-linux-gnu
.extern stderr
.extern fputs
.extern realloc
.extern fflush
.extern fprintf
.extern _Exit
.extern free
.extern write
.extern __errno_location
.extern snprintf
.extern signal
.globl main
.section .rodata
.p2align 4
.Lcerune_sign_f32:
.long 0x80000000
.long 0x00000000
.long 0x00000000
.long 0x00000000
.p2align 4
.Lcerune_sign_f64:
.quad 0x8000000000000000
.quad 0x0000000000000000
.p2align 3
.Lcerune_string_0:
.quad 0x0000000000000004
.byte 230
.byte 151
.byte 165
.byte 0
.section .rodata
cerune_call_site_0_5_67_93:
.asciz " function=0 node=5 bytes=67..93\n"
cerune_call_site_0_5_67_93_alloc:
.asciz "cerune: runtime-v1 code=allocation-failed node=5 bytes=67..93\n"
cerune_call_header:
.asciz "call-v1 reason=depth-limit limit=128"
cerune_call_frame_format:
.asciz "call-v1 frame=%llu"
.data
.p2align 3
cerune_call_depth:
.quad 0x0000000000000000
cerune_call_capacity:
.quad 0x0000000000000000
cerune_call_frames:
.quad 0x0000000000000000
.text
cerune_call_write:
  pushq %rbp
  movq %rsp, %rbp
  subq $80, %rsp
  movq %rdi, -8(%rbp)
  movq stderr@GOTPCREL(%rip), %rsi
  movq 0(%rsi), %rsi
  movq -8(%rbp), %rdi
  callq fputs@PLT
  movq %rbp, %rsp
  popq %rbp
  retq
cerune_call_enter:
  pushq %rbp
  movq %rsp, %rbp
  subq $80, %rsp
  movq %rdi, -8(%rbp)
  movq %rsi, -16(%rbp)
  movq cerune_call_depth(%rip), %r10
  movq %r10, -24(%rbp)
  movq $128, %r11
  cmpq %r11, %r10
  jae .Lcall_overflow
  cmpq cerune_call_capacity(%rip), %r10
  jne .Lcall_push
  testq %r10, %r10
  jne .Lcall_double
  movq $4, %r10
.Lcall_double:
  addq %r10, %r10
  cmpq %r11, %r10
  jbe .Lcall_capacity_ready
  movq %r11, %r10
.Lcall_capacity_ready:
  movq %r10, -32(%rbp)
  shlq $3, %r10
  movq cerune_call_frames(%rip), %rdi
  movq %r10, %rsi
  callq realloc@PLT
  testq %rax, %rax
  je .Lcall_allocation_failed
  movq %rax, cerune_call_frames(%rip)
  movq -32(%rbp), %r10
  movq %r10, cerune_call_capacity(%rip)
.Lcall_push:
  movq -24(%rbp), %r10
  shlq $3, %r10
  addq cerune_call_frames(%rip), %r10
  movq -8(%rbp), %r11
  movq %r11, 0(%r10)
  addq $1, cerune_call_depth(%rip)
  movq %rbp, %rsp
  popq %rbp
  retq
.Lcall_allocation_failed:
  xorl %edi, %edi
  callq fflush@PLT
  movq -16(%rbp), %rdi
  callq cerune_call_write
  jmp .Lcall_stop
.Lcall_overflow:
  xorl %edi, %edi
  callq fflush@PLT
  leaq cerune_call_header(%rip), %rdi
  callq cerune_call_write
  movq -8(%rbp), %rdi
  callq cerune_call_write
  movq $0, -40(%rbp)
.Lcall_history:
  movq stderr@GOTPCREL(%rip), %rdi
  movq 0(%rdi), %rdi
  leaq cerune_call_frame_format(%rip), %rsi
  movq -40(%rbp), %rdx
  xorl %eax, %eax
  callq fprintf@PLT
  movq -40(%rbp), %r10
  shlq $3, %r10
  addq cerune_call_frames(%rip), %r10
  movq 0(%r10), %rdi
  callq cerune_call_write
  addq $1, -40(%rbp)
  movq -40(%rbp), %r10
  cmpq -24(%rbp), %r10
  jb .Lcall_history
.Lcall_stop:
  xorl %edi, %edi
  callq fflush@PLT
  movl $1, %edi
  callq _Exit@PLT
  ud2
cerune_call_finish:
  pushq %rbp
  movq %rsp, %rbp
  subq $80, %rsp
  movq cerune_call_frames(%rip), %rdi
  callq free@PLT
  movq $0, cerune_call_frames(%rip)
  movq $0, cerune_call_capacity(%rip)
  movq %rbp, %rsp
  popq %rbp
  retq
.text
.section .rodata
.Loutput_record:
.asciz "cerune: io-v1 operation=write requested=%llu accepted=%llu%s"
.Loutput_format_error:
.asciz "cerune: output formatting failed%s"
.Loutput_i64:
.asciz "%lld"
.Loutput_u64:
.asciz "%llu"
.Loutput_f32:
.asciz "%.9g"
.Loutput_f64:
.asciz "%.17g"
.Loutput_true:
.asciz "true\n"
.Loutput_false:
.asciz "false\n"
.Loutput_lf:
.asciz "\n"
.Loutput_quote:
.asciz "\""
.text
cerune_output_write:
  subq $40, %rsp
  movq %rsi, %rdx
  movq %rdi, %rsi
  movl $1, %edi
  callq write@PLT
  addq $40, %rsp
  retq
cerune_output_part:
  subq $88, %rsp
  movq %r10, 48(%rsp)
  movq %rax, 56(%rsp)
  movq %rdx, 64(%rsp)
.Loutput_part_loop:
  cmpq $0, 64(%rsp)
  je .Loutput_part_done
  movq 64(%rsp), %rax
  cmpq $65536, %rax
  jbe .Loutput_part_bound
  movl $65536, %eax
.Loutput_part_bound:
  movq %rax, 72(%rsp)
.Loutput_part_write:
  movq 56(%rsp), %rdi
  movq 72(%rsp), %rsi
  callq cerune_output_write
  testq %rax, %rax
  jns .Loutput_part_check
  callq __errno_location@PLT
  cmpl $4, 0(%rax)
  je .Loutput_part_write
  jmp .Loutput_part_failed
.Loutput_part_check:
  testq %rax, %rax
  je .Loutput_part_failed
  cmpq 72(%rsp), %rax
  ja .Loutput_part_failed
  movq 48(%rsp), %r10
  addq %rax, 8(%r10)
  addq %rax, 56(%rsp)
  subq %rax, 64(%rsp)
  jmp .Loutput_part_loop
.Loutput_part_done:
  addq $88, %rsp
  retq
.Loutput_part_failed:
  movq 48(%rsp), %r10
  callq cerune_output_failed
  ud2
cerune_output_failed:
  subq $584, %rsp
  leaq 64(%rsp), %rdi
  movl $512, %esi
  leaq .Loutput_record(%rip), %rdx
  movq 0(%r10), %rcx
  movq 8(%r10), %r8
  movq 16(%r10), %r9
  xorl %eax, %eax
  callq snprintf@PLT
  leaq 64(%rsp), %r10
  callq cerune_output_diagnostic
  ud2
cerune_output_diagnostic:
  subq $40, %rsp
  testl %eax, %eax
  jle .Loutput_exit
  cmpl $512, %eax
  jb .Loutput_diag_write
  movl $511, %eax
.Loutput_diag_write:
  movl %eax, %edx
  movq %r10, %rsi
  movl $2, %edi
  callq write@PLT
.Loutput_exit:
  movl $1, %edi
  callq _Exit@PLT
  ud2
cerune_output_i64:
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $0, 152(%rsp)
  leaq 160(%rsp), %rdi
  movl $128, %esi
  leaq .Loutput_i64(%rip), %rdx
  movq %rax, %rcx
  xorl %eax, %eax
  callq snprintf@PLT
  cmpl $127, %eax
  jae .Loutput_format_failed
  leaq 160(%rsp), %rcx
  movb $10, 0(%rcx,%rax,1)
  addq 104(%rsp), %rax
  movq %rax, 64(%rsp)
  movq %rcx, 96(%rsp)
  jmp .Loutput_begin
cerune_output_u64:
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $0, 152(%rsp)
  leaq 160(%rsp), %rdi
  movl $128, %esi
  leaq .Loutput_u64(%rip), %rdx
  movq %rax, %rcx
  xorl %eax, %eax
  callq snprintf@PLT
  cmpl $127, %eax
  jae .Loutput_format_failed
  leaq 160(%rsp), %rcx
  movb $10, 0(%rcx,%rax,1)
  addq 104(%rsp), %rax
  movq %rax, 64(%rsp)
  movq %rcx, 96(%rsp)
  jmp .Loutput_begin
cerune_output_f32:
  cvtss2sd %xmm0, %xmm0
  movq %xmm0, %rax
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $0, 152(%rsp)
  leaq 160(%rsp), %rdi
  movl $128, %esi
  leaq .Loutput_f32(%rip), %rdx
  movl $1, %eax
  callq snprintf@PLT
  cmpl $127, %eax
  jae .Loutput_format_failed
  leaq 160(%rsp), %rcx
  movb $10, 0(%rcx,%rax,1)
  addq 104(%rsp), %rax
  movq %rax, 64(%rsp)
  movq %rcx, 96(%rsp)
  jmp .Loutput_begin
cerune_output_f64:
  movq %xmm0, %rax
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $0, 152(%rsp)
  leaq 160(%rsp), %rdi
  movl $128, %esi
  leaq .Loutput_f64(%rip), %rdx
  movl $1, %eax
  callq snprintf@PLT
  cmpl $127, %eax
  jae .Loutput_format_failed
  leaq 160(%rsp), %rcx
  movb $10, 0(%rcx,%rax,1)
  addq 104(%rsp), %rax
  movq %rax, 64(%rsp)
  movq %rcx, 96(%rsp)
  jmp .Loutput_begin
cerune_output_bool:
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $0, 152(%rsp)
  testq %rax, %rax
  je .Loutput_bool_false
  leaq .Loutput_true(%rip), %rax
  movq $4, 64(%rsp)
  jmp .Loutput_bool_ready
.Loutput_bool_false:
  leaq .Loutput_false(%rip), %rax
  movq $5, 64(%rsp)
.Loutput_bool_ready:
  movq %rax, 96(%rsp)
  movq 104(%rsp), %rax
  addq %rax, 64(%rsp)
  jmp .Loutput_begin
cerune_output_string:
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $1, 152(%rsp)
  movq 0(%rax), %rax
  addq 104(%rsp), %rax
  movq %rax, 64(%rsp)
  jmp .Loutput_begin
cerune_output_quoted:
  subq $936, %rsp
  movq %rax, 96(%rsp)
  movq %r10, 104(%rsp)
  movq %r11, 80(%rsp)
  movq $2, 152(%rsp)
  movq $0, 112(%rsp)
  movq 104(%rsp), %rax
  addq $2, %rax
  movq %rax, 64(%rsp)
.Loutput_count:
  movq 96(%rsp), %rdx
  movq 112(%rsp), %rax
  cmpq 0(%rdx), %rax
  je .Loutput_begin
  movzbl 8(%rdx,%rax,1), %eax
  leaq 160(%rsp), %rcx
  callq cerune_output_escape
  addq %rax, 64(%rsp)
  incq 112(%rsp)
  jmp .Loutput_count
.Loutput_format_failed:
  leaq 416(%rsp), %rdi
  movl $512, %esi
  leaq .Loutput_format_error(%rip), %rdx
  movq 80(%rsp), %rcx
  xorl %eax, %eax
  callq snprintf@PLT
  leaq 416(%rsp), %r10
  callq cerune_output_diagnostic
  ud2
.Loutput_begin:
  movq $0, 72(%rsp)
  movl $13, %edi
  movl $1, %esi
  callq signal@PLT
  cmpq $-1, %rax
  je .Loutput_failed
  movq %rax, 88(%rsp)
  cmpq $2, 152(%rsp)
  je .Loutput_quoted
  cmpq $1, 152(%rsp)
  je .Loutput_raw
  movq 96(%rsp), %rax
  movq 64(%rsp), %rdx
  leaq 64(%rsp), %r10
  callq cerune_output_part
  jmp .Loutput_end
.Loutput_raw:
  movq 96(%rsp), %rax
  movq 0(%rax), %rdx
  addq $8, %rax
  leaq 64(%rsp), %r10
  callq cerune_output_part
  jmp .Loutput_newline
.Loutput_quoted:
  leaq .Loutput_quote(%rip), %rax
  movl $1, %edx
  leaq 64(%rsp), %r10
  callq cerune_output_part
  movq $0, 112(%rsp)
  movq $0, 120(%rsp)
.Loutput_quote_loop:
  movq 96(%rsp), %rdx
  movq 112(%rsp), %rax
  cmpq 0(%rdx), %rax
  je .Loutput_quote_tail
  cmpq $250, 120(%rsp)
  jbe .Loutput_quote_byte
  leaq 160(%rsp), %rax
  movq 120(%rsp), %rdx
  leaq 64(%rsp), %r10
  callq cerune_output_part
  movq $0, 120(%rsp)
.Loutput_quote_byte:
  movq 96(%rsp), %rdx
  movq 112(%rsp), %rax
  movzbl 8(%rdx,%rax,1), %eax
  leaq 160(%rsp), %rcx
  addq 120(%rsp), %rcx
  callq cerune_output_escape
  addq %rax, 120(%rsp)
  incq 112(%rsp)
  jmp .Loutput_quote_loop
.Loutput_quote_tail:
  leaq 160(%rsp), %rax
  movq 120(%rsp), %rdx
  leaq 64(%rsp), %r10
  callq cerune_output_part
  leaq .Loutput_quote(%rip), %rax
  movl $1, %edx
  leaq 64(%rsp), %r10
  callq cerune_output_part
.Loutput_newline:
  leaq .Loutput_lf(%rip), %rax
  movq 104(%rsp), %rdx
  leaq 64(%rsp), %r10
  callq cerune_output_part
  jmp .Loutput_end
.Loutput_end:
  movl $13, %edi
  movq 88(%rsp), %rsi
  callq signal@PLT
  cmpq $-1, %rax
  je .Loutput_failed
  addq $936, %rsp
  retq
.Loutput_failed:
  leaq 64(%rsp), %r10
  callq cerune_output_failed
  ud2
cerune_output_escape:
  cmpl $0, %eax
  je .Loutput_escape_0
  cmpl $1, %eax
  je .Loutput_escape_1
  cmpl $2, %eax
  je .Loutput_escape_2
  cmpl $3, %eax
  je .Loutput_escape_3
  cmpl $4, %eax
  je .Loutput_escape_4
  cmpl $5, %eax
  je .Loutput_escape_5
  cmpl $6, %eax
  je .Loutput_escape_6
  cmpl $7, %eax
  je .Loutput_escape_7
  cmpl $8, %eax
  je .Loutput_escape_8
  cmpl $9, %eax
  je .Loutput_escape_9
  cmpl $10, %eax
  je .Loutput_escape_10
  cmpl $11, %eax
  je .Loutput_escape_11
  cmpl $12, %eax
  je .Loutput_escape_12
  cmpl $13, %eax
  je .Loutput_escape_13
  cmpl $14, %eax
  je .Loutput_escape_14
  cmpl $15, %eax
  je .Loutput_escape_15
  cmpl $16, %eax
  je .Loutput_escape_16
  cmpl $17, %eax
  je .Loutput_escape_17
  cmpl $18, %eax
  je .Loutput_escape_18
  cmpl $19, %eax
  je .Loutput_escape_19
  cmpl $20, %eax
  je .Loutput_escape_20
  cmpl $21, %eax
  je .Loutput_escape_21
  cmpl $22, %eax
  je .Loutput_escape_22
  cmpl $23, %eax
  je .Loutput_escape_23
  cmpl $24, %eax
  je .Loutput_escape_24
  cmpl $25, %eax
  je .Loutput_escape_25
  cmpl $26, %eax
  je .Loutput_escape_26
  cmpl $27, %eax
  je .Loutput_escape_27
  cmpl $28, %eax
  je .Loutput_escape_28
  cmpl $29, %eax
  je .Loutput_escape_29
  cmpl $30, %eax
  je .Loutput_escape_30
  cmpl $31, %eax
  je .Loutput_escape_31
  cmpl $34, %eax
  je .Loutput_escape_34
  cmpl $92, %eax
  je .Loutput_escape_92
  cmpl $127, %eax
  je .Loutput_escape_127
  movb %al, 0(%rcx)
  movl $1, %eax
  retq
.Loutput_escape_0:
  movb $92, 0(%rcx)
  movb $48, 1(%rcx)
  movl $2, %eax
  retq
.Loutput_escape_1:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $49, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_2:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $50, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_3:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $51, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_4:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $52, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_5:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $53, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_6:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $54, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_7:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $55, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_8:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $56, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_9:
  movb $92, 0(%rcx)
  movb $116, 1(%rcx)
  movl $2, %eax
  retq
.Loutput_escape_10:
  movb $92, 0(%rcx)
  movb $110, 1(%rcx)
  movl $2, %eax
  retq
.Loutput_escape_11:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $98, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_12:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $99, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_13:
  movb $92, 0(%rcx)
  movb $114, 1(%rcx)
  movl $2, %eax
  retq
.Loutput_escape_14:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $101, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_15:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $48, 3(%rcx)
  movb $102, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_16:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $48, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_17:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $49, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_18:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $50, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_19:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $51, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_20:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $52, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_21:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $53, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_22:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $54, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_23:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $55, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_24:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $56, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_25:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $57, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_26:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $97, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_27:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $98, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_28:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $99, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_29:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $100, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_30:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $101, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_31:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $49, 3(%rcx)
  movb $102, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.Loutput_escape_34:
  movb $92, 0(%rcx)
  movb $34, 1(%rcx)
  movl $2, %eax
  retq
.Loutput_escape_92:
  movb $92, 0(%rcx)
  movb $92, 1(%rcx)
  movl $2, %eax
  retq
.Loutput_escape_127:
  movb $92, 0(%rcx)
  movb $117, 1(%rcx)
  movb $123, 2(%rcx)
  movb $55, 3(%rcx)
  movb $102, 4(%rcx)
  movb $125, 5(%rcx)
  movl $6, %eax
  retq
.text
.p2align 4
cerune_string_equal:
  movq 0(%rdi), %rdx
  cmpq 0(%rsi), %rdx
  jne .Lstring_different
  xorq %r8, %r8
.Lstring_compare:
  cmpq %rdx, %r8
  je .Lstring_equal
  movzbl 8(%rdi,%r8,1), %eax
  cmpb 8(%rsi,%r8,1), %al
  jne .Lstring_different
  incq %r8
  jmp .Lstring_compare
.Lstring_equal:
  movl $1, %eax
  retq
.Lstring_different:
  xorl %eax, %eax
  retq
# cerune-origin: synthetic
.p2align 4
cerune_fn_echo_0:
  pushq %rbp
  movq %rsp, %rbp
  subq $16, %rsp
# cerune-origin: synthetic
# cerune-mir: v1 synthetic ABI setup/exit
  movq %rdi, -8(%rbp)
# cerune-origin: synthetic
# cerune-mir: v1 synthetic ABI setup/exit
  jmp .Lcerune_fn_0_block_0
# cerune-origin: synthetic
# cerune-mir: v1 fn_0 bb0 block -> lir 2 (function-entry)
cerune_origin_mir_fn_0_bb0_block_lir2:
.Lcerune_fn_0_block_0:
# mir_block
# cerune-origin: #1 bytes 36..41
cerune_origin_n1_fn_0_3:
# cerune-mir: v1 fn_0 bb0 i0 -> lir 3 (source)
cerune_origin_mir_fn_0_bb0_i0_lir3:
  movq -8(%rbp), %rax
# cerune-origin: #1 bytes 36..41
cerune_origin_n1_fn_0_4:
# cerune-mir: v1 fn_0 bb0 i0 -> lir 4 (source)
cerune_origin_mir_fn_0_bb0_i0_lir4:
  movq %rax, -16(%rbp)
# cerune-origin: #0 bytes 29..42
cerune_origin_n0_fn_0_5:
# cerune-mir: v1 fn_0 bb0 i1 -> lir 5 (source)
cerune_origin_mir_fn_0_bb0_i1_lir5:
  movq -16(%rbp), %rax
# cerune-origin: #0 bytes 29..42
cerune_origin_n0_fn_0_6:
# cerune-mir: v1 fn_0 bb0 i1 -> lir 6 (source)
cerune_origin_mir_fn_0_bb0_i1_lir6:
  addq $16, %rsp
  popq %rbp
  retq
# cerune-origin: #0 bytes 29..42
cerune_origin_n0_fn_0_7:
# cerune-mir: v1 fn_0 bb1 block -> lir 7 (after-return)
cerune_origin_mir_fn_0_bb1_block_lir7:
.Lcerune_fn_0_block_1:
# mir_block
# cerune-origin: synthetic
# cerune-mir: v1 fn_0 bb1 i2 -> lir 8 (function-end)
cerune_origin_mir_fn_0_bb1_i2_lir8:
  ud2
# cerune-origin: synthetic
.p2align 4
main:
  pushq %rbp
  movq %rsp, %rbp
  subq $32, %rsp
# cerune-origin: synthetic
# cerune-mir: v1 synthetic ABI setup/exit
  jmp .Lcerune_block_0
# cerune-origin: synthetic
# cerune-mir: v1 main bb0 block -> lir 1 (function-entry)
cerune_origin_mir_main_bb0_block_lir1:
.Lcerune_block_0:
# mir_block
# cerune-origin: #3 bytes 51..58
cerune_origin_n3_main_2:
# cerune-mir: v1 main bb0 i0 -> lir 2 (source)
cerune_origin_mir_main_bb0_i0_lir2:
  leaq .Lcerune_string_0(%rip), %rax
# cerune-origin: #3 bytes 51..58
cerune_origin_n3_main_3:
# cerune-mir: v1 main bb0 i0 -> lir 3 (source)
cerune_origin_mir_main_bb0_i0_lir3:
  movq %rax, -8(%rbp)
# cerune-origin: #2 bytes 45..60
cerune_origin_n2_main_4:
# cerune-mir: v1 main bb0 i1 -> lir 4 (source)
cerune_origin_mir_main_bb0_i1_lir4:
  movq -8(%rbp), %rax
# cerune-origin: #2 bytes 45..60
cerune_origin_n2_main_5:
# cerune-mir: v1 main bb0 i1 -> lir 5 (source)
cerune_origin_mir_main_bb0_i1_lir5:
  movl $1, %r10d
  leaq .Lcerune_output_origin_0(%rip), %r11
  callq cerune_output_string
# cerune-origin: #6 bytes 72..92
cerune_origin_n6_main_6:
# cerune-mir: v1 main bb0 i2 -> lir 6 (source)
cerune_origin_mir_main_bb0_i2_lir6:
  movabsq $-1, %rax
# cerune-origin: #6 bytes 72..92
cerune_origin_n6_main_7:
# cerune-mir: v1 main bb0 i2 -> lir 7 (source)
cerune_origin_mir_main_bb0_i2_lir7:
  movq %rax, -16(%rbp)
# cerune-origin: #5 bytes 67..93
cerune_origin_n5_main_8:
# cerune-mir: v1 main bb0 i3 -> lir 8 (source)
cerune_origin_mir_main_bb0_i3_lir8:
  leaq cerune_call_site_0_5_67_93(%rip), %rdi
  leaq cerune_call_site_0_5_67_93_alloc(%rip), %rsi
  callq cerune_call_enter
  movq -16(%rbp), %rdi
  callq cerune_fn_echo_0
  subq $1, cerune_call_depth(%rip)
# cerune-origin: #5 bytes 67..93
cerune_origin_n5_main_9:
# cerune-mir: v1 main bb0 i3 -> lir 9 (source)
cerune_origin_mir_main_bb0_i3_lir9:
  movq %rax, -24(%rbp)
# cerune-origin: #4 bytes 61..95
cerune_origin_n4_main_10:
# cerune-mir: v1 main bb0 i4 -> lir 10 (source)
cerune_origin_mir_main_bb0_i4_lir10:
  movq -24(%rbp), %rax
# cerune-origin: #4 bytes 61..95
cerune_origin_n4_main_11:
# cerune-mir: v1 main bb0 i4 -> lir 11 (source)
cerune_origin_mir_main_bb0_i4_lir11:
  movl $1, %r10d
  leaq .Lcerune_output_origin_1(%rip), %r11
  callq cerune_output_u64
# cerune-origin: synthetic
# cerune-mir: v1 main bb0 i5 -> lir 12 (function-end)
cerune_origin_mir_main_bb0_i5_lir12:
  jmp .Lcerune_block_1
# cerune-origin: synthetic
# cerune-mir: v1 synthetic ABI setup/exit
.Lcerune_block_1:
# main_exit
# cerune-origin: synthetic
  callq cerune_call_finish
  xorl %eax, %eax
  addq $32, %rsp
  popq %rbp
  retq
.section .rodata
.Lcerune_output_origin_0:
.asciz " node=2 bytes=45..60\n"
.Lcerune_output_origin_1:
.asciz " node=4 bytes=61..95\n"
.section .note.GNU-stack,"",@progbits
