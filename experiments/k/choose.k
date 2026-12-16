module CHOOSE-SYNTAX
  imports INT
  imports BOOL
  syntax Site ::= site(Int, Int, Int, Int) [symbol(site)]
  syntax Val ::= num(Int) | truth(Bool)
  syntax Exp ::= Val | "argument" | local(Int)
               | add(Site, Exp, Exp) [seqstrict(2,3)]
               | lt(Exp, Exp) [seqstrict]
               | andThen(Exp, Exp) [strict(1)]
  syntax LoopStep ::= "recheck" | doUpdate(Stmt)
  syntax Stmt ::= when(Site, Exp, Stmt, Stmt) [strict(2)]
                | ret(Site, Exp) [strict(2)]
                | "done" | seq(Stmt, Stmt) | store(Int, Exp) [strict(2)]
                | loop(Exp, LoopStep, Stmt) | "skipRest" | "leaveLoop"
endmodule

module CHOOSE-CALL
  imports CHOOSE-SYNTAX
  imports LIST
  imports MAP
  syntax KResult ::= Val
  syntax KItem ::= "again" | "endCall"
                 | testLoop(Exp, Exp, LoopStep, Stmt) [strict(1)]
                 | afterBody(Exp, LoopStep, Stmt)
  syntax Observation ::= enteredRight(Int) [symbol(enteredRight)]
                       | enteredUpdate(Int) [symbol(enteredUpdate)]
                       | decided(Int, Bool, Site) [symbol(decided)]
                       | returned(Int, Int, Site) [symbol(returned)]
                       | integerOverflow(Int, Site) [symbol(integerOverflow)]

  configuration <state>
                  <k> again </k> <body> $PGM:Stmt </body>
                  <input> 0 </input> <events> .List </events>
                  <locals> .Map </locals>
                </state>

  rule <k> argument => num(I) ... </k> <input> I </input>
  rule add(_, num(A), num(B)) => num(A +Int B) requires A +Int B <=Int 255
  rule <k> (add(S, num(A), num(B)) ~> _:K) => endCall </k>
       <input> I </input> <events> L => L ListItem(integerOverflow(I, S)) </events>
       requires A +Int B >Int 255
  rule lt(num(A), num(B)) => truth(true) requires A <Int B
  rule lt(num(A), num(B)) => truth(false) requires A >=Int B
  rule andThen(truth(false), _) => truth(false)
  rule <k> andThen(truth(true), R) => R ... </k> <input> I </input>
       <events> L => L ListItem(enteredRight(I)) </events>

  rule <k> when(S, truth(true), T, _) => T ... </k> <input> I </input>
       <events> L => L ListItem(decided(I, true, S)) </events>
  rule <k> when(S, truth(false), _, F) => F ... </k> <input> I </input>
       <events> L => L ListItem(decided(I, false, S)) </events>
  rule <k> (ret(S, num(V)) ~> _:K) => endCall </k> <input> I </input>
       <events> L => L ListItem(returned(I, V, S)) </events>

  rule done => .K
  rule seq(A, B) => A ~> B
  rule <k> store(N, num(V)) => .K ... </k> <locals> M => M [ N <- V ] </locals>
  rule <k> local(N) => num(V) ... </k> <locals> ... N |-> V:Int ... </locals>

  // Keep the original condition for the next test. Only if produces a branch in trace-v1.
  rule loop(C, U, B) => testLoop(C, C, U, B)
  rule testLoop(truth(false), _, _, _) => .K
  rule testLoop(truth(true), C, U, B) => B ~> afterBody(C, U, B)

  // Discard pending statements up to the innermost loop. Continue resumes that loop.
  rule skipRest ~> _:Stmt => skipRest
  rule leaveLoop ~> _:Stmt => leaveLoop
  rule skipRest ~> afterBody(C, U, B) => afterBody(C, U, B)
  rule leaveLoop ~> afterBody(_, _, _) => .K
  rule afterBody(C, recheck, B) => loop(C, recheck, B)
  rule <k> afterBody(C, doUpdate(U), B) => U ~> loop(C, doUpdate(U), B) ... </k>
       <input> I </input> <events> L => L ListItem(enteredUpdate(I)) </events>
endmodule

module CHOOSE
  imports CHOOSE-CALL

  rule <k> again => B </k> <body> B:Stmt </body> <input> I </input> requires I <Int 256
  rule <k> again => .K </k> <input> 256 </input>
  rule <k> endCall => again </k> <input> I => I +Int 1 </input> <locals> _ => .Map </locals>
endmodule
