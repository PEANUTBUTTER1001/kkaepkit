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
