package dev.kkaepkit

import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Handler
import android.os.Looper
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.*
import androidx.compose.ui.viewinterop.AndroidView
import java.io.DataInputStream
import java.net.Socket
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread

private const val MAX_VIDEO=4*1024*1024
private fun micros()=System.nanoTime()/1000
private data class Tile(val id:String,val x:Float,val y:Float,val width:Float,val height:Float)
private data class Display(val ratio:Float=0.9f, val message:String="영상을 시작하고 있어요.",val stats:String="",val tiles:List<Tile> = emptyList(),val stopped:Boolean=false)

@Composable
internal fun VideoPanel(link:Link,epoch:Long,overlay:Boolean,pieces:Map<String,String>,aspect:Float,reconnect:Boolean) {
    var generation by remember { mutableIntStateOf(0) }
    key(generation){
        Stream(link,epoch,overlay,pieces,aspect,reconnect){ generation++ }
    }
}

@Composable
private fun Stream(link:Link,epoch:Long,overlay:Boolean,pieces:Map<String,String>,aspect:Float,
                   reconnect:Boolean,retry:()->Unit) {
    var screen by remember { mutableStateOf(Display()) }
    val player=remember(aspect) { Player(link,epoch,aspect){ screen=it } }
    SideEffect { player.reconnect=reconnect }
    DisposableEffect(player) { onDispose { player.stop() } }
    BoxWithConstraints(Modifier.aspectRatio(screen.ratio).background(Color.Black),contentAlignment=Alignment.Center) {
        AndroidView(factory={ ctx -> SurfaceView(ctx).also { it.holder.addCallback(player) } },
            modifier=Modifier.clipToBounds().aspectRatio(screen.ratio))
        if(screen.message.isEmpty()) screen.tiles.forEach { tile ->
            val state=pieces[tile.id]
            val caption=when(state){
                "min" -> "창이 최소화됐어요"
                "closed" -> "창이 닫혔어요"
                "hidden" -> "화면을 가렸어요."
                "outside" -> "선택 영역이 창 밖에 있어요."
                "failed" -> "화면을 가져오지 못했어요."
                else -> ""
            }
            val color=when(tile.id) {
                "A" -> Color(0xff0b5fbf)
                "B" -> Color(0xffa3226b)
                "C" -> Color(0xff007459)
                else -> Color(0xff895000)
            }
            Box(Modifier.align(Alignment.TopStart).offset(maxWidth*tile.x,maxHeight*tile.y)
                .size(maxWidth*tile.width,maxHeight*tile.height)
                .background(if(caption.isEmpty()) Color.Transparent else Color(0xff10171b))) {
                BasicText(tile.id,Modifier.align(Alignment.TopEnd).background(color).padding(horizontal=5.dp),
                    style=TextStyle(color=Color.White,fontSize=12.sp))
                if(caption.isNotEmpty()) BasicText(caption,Modifier.align(Alignment.Center),
                    style=TextStyle(color=Color.White,fontSize=12.sp))
            }
        }
        if(screen.message.isNotEmpty()) Box(Modifier.fillMaxSize().background(Color.Black),contentAlignment=Alignment.Center) {
            Column(horizontalAlignment=Alignment.CenterHorizontally){
                BasicText(screen.message,style=TextStyle(color=Color.White,fontSize=14.sp))
                if(screen.stopped)BasicText("영상 다시 시작",Modifier.clickable(role=Role.Button,onClick=retry)
                    .padding(14.dp),style=TextStyle(color=Color.White,fontSize=14.sp))
            }
        } else if(overlay) BasicText(screen.stats,Modifier.align(Alignment.BottomStart)
            .background(Color(0xb0000000)).padding(6.dp),style=TextStyle(color=Color.White,fontSize=12.sp))
    }
}

private class Player(val link:Link,val epoch:Long,val aspect:Float,val display:(Display)->Unit): SurfaceHolder.Callback {
    @Volatile var reconnect=false
    private val handler=Handler(Looper.getMainLooper())
    @Volatile private var current: Run?=null
    override fun surfaceChanged(holder:SurfaceHolder,format:Int,w:Int,h:Int) {}
    override fun surfaceDestroyed(holder:SurfaceHolder)=stop()
    override fun surfaceCreated(holder:SurfaceHolder){
        stop()
        display(Display())
        val run=Run(holder.surface)
        current=run
        thread(name="KkaepKit video"){ run.play() }
    }
    fun stop(){
        val old=current
        current=null
        link.report=null
        if(old!=null) thread { runCatching { old.raw?.close() } }
    }

    private inner class Run(val surface:Surface) {
        @Volatile var raw:Socket?=null
        @Volatile var attempt=0
        private val recovery=VideoRecovery()
        fun active()=current===this && surface.isValid && link.endpoint(epoch)!=null
        fun update(d:Display,n:Int) { handler.post { if(current===this && attempt==n) display(d) } }
        fun play(){
            while(active()){
                val ep=link.endpoint(epoch) ?: break
                try {
                    if(!recovery.canStart(android.os.SystemClock.elapsedRealtime(),reconnect))break
                    ep.network.socketFactory.createSocket().use { transport ->
                        raw=transport
                        if(!active())return
                        ep.open(transport).use { tls ->
                            val channel=Channel(tls)
                            channel.send("hello","v" to 1,"channel" to "video","session" to ep.session,
                                "epoch" to epoch,"aspect" to aspect,"low" to recovery.low)
                            val input=DataInputStream(tls.inputStream)
                            var best=Long.MAX_VALUE
                            var offset=0L
                            repeat(5) {
                                val start=micros()
                                tls.outputStream.write(1)
                                tls.outputStream.flush()
                                val pc=input.readLong()
                                val end=micros()
                                if(end-start<best){best=end-start;offset=(end+start)/2-pc}
                            }
                            val header=channel.read()
                            require(header.getString("op")=="start" && header.getLong("epoch")==epoch)
                            val w=header.getInt("w")
                            val h=header.getInt("h")
                            require(w in 2..1280 && h in 2..1280 && minOf(w,h)<=720 && w%2==0 && h%2==0)
                            val sw=header.getInt("sw")
                            val sh=header.getInt("sh")
                            require(sw in 1..65536 && sh in 1..65536)
                            val rows=header.optJSONArray("tiles")
                            val count=rows?.length() ?: 0
                            require(count in 0..4)
                            val tiles=List(count){ i ->
                                val item=rows!!.getJSONObject(i)
                                val id=item.getString("id")
                                require(id in listOf("A","B","C","D"))
                                val rect=item.getJSONObject("rect")
                                val x=rect.getInt("x")
                                val y=rect.getInt("y")
                                val tw=rect.getInt("w")
                                val th=rect.getInt("h")
                                require(x in 0 until w && y in 0 until h && tw in 1..w-x && th in 1..h-y)
                                Tile(id,x.toFloat()/w,y.toFloat()/h,tw.toFloat()/w,th.toFloat()/h)
                            }
                            decode(input,offset,w,h,sw.toFloat()/sh,attempt,tiles)
                        }
                    }
                } catch(e:Exception) {
                    if(current!==this)return
                    attempt++
                    link.report=null
                    val wait=recovery.failed(android.os.SystemClock.elapsedRealtime(),reconnect) ?: break
                    update(Display(message="영상을 다시 시작하고 있어요."),attempt)
                    Thread.sleep(wait)
                }
            }
            update(Display(message="영상이 중지됐어요.",stopped=true),attempt)
        }

        private fun decode(input:DataInputStream,offset:Long,w:Int,h:Int,ratio:Float,n:Int,tiles:List<Tile>){
            val codec=MediaCodec.createDecoderByType("video/avc")
            val pending=ConcurrentHashMap<Long,LongArray>()
            val samples=ArrayList<LongArray>()
            val trace=android.util.Log.isLoggable("KkaepFrames",android.util.Log.VERBOSE)
            var mark=micros()
            var shown=false
            try{
                val format=MediaFormat.createVideoFormat("video/avc",w,h)
                format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE,MAX_VIDEO)
                codec.configure(format,surface,null,0)
                codec.setOnFrameRenderedListener({ _,pts,time ->
                    if(!active() || n!=attempt)return@setOnFrameRenderedListener
                    val f=pending.remove(pts) ?: return@setOnFrameRenderedListener
                    val rendered=time/1000
                    if(!shown){shown=true;display(Display(ratio,"",tiles=tiles))}
                    val correction=link.clockOffset ?: offset
                    // Match the PC trace by the conversion timestamp, not a reusable sequence number.
                    if(trace)android.util.Log.v("KkaepFrames","${f[2]},${f[3]},${f[4]},${f[5]},$rendered,$correction")
                    samples.add(longArrayOf(f[1]-f[0],f[2]-f[1],f[3]-f[2],f[4]-f[3]-correction,
                        f[5]-f[4],rendered-f[5],rendered-f[0]-correction,f[6]))
                    val span=rendered-mark
                    if(span>=1_000_000 && samples.isNotEmpty()){
                        recovery.rendered()
                        val r=LongArray(10)
                        for(i in 0..6)r[i]=samples.map{it[i]}.sorted()[samples.size/2].coerceAtLeast(0)
                        r[7]=samples.map{it[6]}.sorted()[(samples.size*95-1)/100].coerceAtLeast(0)
                        r[8]=(samples.size*1_000_000L+span/2)/span
                        r[9]=samples.sumOf{it[7]}*8000/span
                        link.report=epoch to r
                        val caption="가져오기 %d · 압축 %d · 전송 %d · 표시 %d ms\n%dp · 초당 %d장 · %.2f Mbps"
                            .format((r[0]+r[1])/1000,r[2]/1000,r[3]/1000,(r[4]+r[5])/1000,h,r[8],r[9]/1000.0)
                        display(Display(ratio,"",caption,tiles))
                        mark=rendered
                        samples.clear()
                    }
                },handler)
                codec.start()
                val bytes=ByteArray(MAX_VIDEO)
                var seq=0L
                val draining=AtomicBoolean(true)
                val lastOutput=AtomicLong(micros())
                // A blocked TLS read must not delay a decoded frame until the next packet.
                val output=thread(name="KkaepKit decoded video"){
                    val info=MediaCodec.BufferInfo()
                    try{
                        while(draining.get() && active()){
                            var latest=-1
                            var pts=0L
                            var wait=20_000L
                            while(draining.get() && active()){
                                val index=codec.dequeueOutputBuffer(info,wait)
                                if(index<0)break
                                wait=0L
                                if(info.size==0){
                                    codec.releaseOutputBuffer(index,false)
                                    continue
                                }
                                // Discard only superseded decoded output, never H.264 input.
                                if(latest>=0){
                                    pending.remove(pts)
                                    codec.releaseOutputBuffer(latest,false)
                                }
                                latest=index
                                pts=info.presentationTimeUs
                                val decoded=micros()
                                lastOutput.set(decoded)
                                pending.computeIfPresent(pts){ _,f -> f.apply { this[5]=decoded } }
                            }
                            if(latest>=0)codec.releaseOutputBuffer(latest,draining.get() && active())
                        }
                    }catch(e:Exception){
                        // Unblock this attempt before retrying on a new socket.
                        if(draining.getAndSet(false))runCatching { raw?.close() }
                    }
                }
                try{
                    while(active()){
                        val length=input.readInt()
                        require(length in 49..MAX_VIDEO && input.readUnsignedByte()==2)
                        val flag=input.readUnsignedByte()
                        require(flag in 0..1 && input.readLong()==epoch && input.readLong()==seq)
                        val f=LongArray(7)
                        repeat(4){f[it]=input.readLong()}
                        input.readFully(bytes,0,length-48)
                        f[4]=micros()
                        f[6]=length+6L
                        val pts=seq*1_000_000/30
                        pending[pts]=f
                        if(seq>90)pending.remove((seq-91)*1_000_000/30)
                        val start=micros()
                        var index=codec.dequeueInputBuffer(1000)
                        while(index<0 && active()){
                            check(draining.get())
                            check(micros()-start<2_000_000)
                            index=codec.dequeueInputBuffer(1000)
                        }
                        if(!active())return
                        codec.getInputBuffer(index)!!.apply {clear();put(bytes,0,length-48)}
                        codec.queueInputBuffer(index,0,length-48,pts,flag)
                        seq++
                        check(draining.get() && micros()-lastOutput.get()<3_000_000)
                    }
                }finally{
                    draining.set(false)
                    output.join()
                }
            }finally{codec.release()}
        }
    }
}