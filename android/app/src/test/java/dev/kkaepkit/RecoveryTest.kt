package dev.kkaepkit

// Run on a host JVM after :app:compileDebugUnitTestKotlin.
fun main(){
    repeat(10) { index ->
        val start=index*70_000L
        val cycle=Recovery(start,true)
        repeat(20){ i ->
            val now=start+i*3000L
            check(cycle.begin(now))
            check(!cycle.begin(now))
            check(cycle.delay(now+1)==2999L)
        }
        check(cycle.attempts==20)
        check(!cycle.begin(start+60_000))
        check(cycle.delay(start+60_000)==null)
    }
    val delayed=Recovery(0,true)
    check(delayed.begin(0) && delayed.begin(59_800))
    check(delayed.delay(59_800)==200L)
    check(!delayed.begin(60_001))
    val manual=Recovery(0,true)
    check(manual.begin(0) && manual.begin(1000,true))
    check(manual.delay(1001)==2999L && !manual.begin(60_000,true))
    check(!Recovery(0,false).begin(0))
    println("Recovery timing passed")
}
