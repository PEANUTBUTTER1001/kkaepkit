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
    val video=VideoRecovery()
    repeat(3){check(video.failed(it*500L,true)==500L)}
    check(video.low)
    check(video.failed(1500,true)==500L && video.failed(2000,true)==3000L)
    check(!video.canStart(3000,false))
    check(video.failed(59_900,true)==100L && !video.canStart(60_000,true))
    video.rendered()
    check(!video.low && video.canStart(70_000,false))
    repeat(4){check(video.failed(70_000+500L*it,false)==500L)}
    check(video.failed(72_000,false)==null)
    println("Recovery timing passed")
}
