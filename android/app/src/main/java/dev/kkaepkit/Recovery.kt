package dev.kkaepkit

// Elapsed time includes device sleep. Never queue attempts or catch up missed ticks.
internal class Recovery(start:Long, val automatic:Boolean) {
    private val deadline=start+60_000L
    private var next=start
    var attempts=0
        private set

    fun remaining(now:Long) = (deadline-now).coerceAtLeast(0L)
    fun delay(now:Long):Long? {
        if(!automatic || remaining(now)==0L)return null
        return (next-now).coerceIn(0L,remaining(now))
    }
    fun begin(now:Long,manual:Boolean=false):Boolean {
        val wait=delay(now) ?: return false
        if(wait>0 && !manual)return false
        next=now+3_000L
        attempts++
        return true
    }
}

// Separate retry policy for the video socket. Never replays a control request.
internal class VideoRecovery {
    private var failures=0
    private var deadline=0L
    val low:Boolean @Synchronized get()=failures>=3

    @Synchronized fun canStart(now:Long,automatic:Boolean):Boolean =
        failures==0 || (now<deadline && (failures<5 || automatic))

    @Synchronized fun failed(now:Long,automatic:Boolean):Long? {
        if(failures==0)deadline=now+60_000L
        failures++
        if(!canStart(now,automatic))return null
        return minOf(if(failures<5)500L else 3000L,deadline-now)
    }

    @Synchronized fun rendered(){
        failures=0
    }
}
