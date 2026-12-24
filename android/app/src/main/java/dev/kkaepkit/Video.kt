package dev.kkaepkit

import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Handler
import android.os.Looper
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.*
import androidx.compose.ui.viewinterop.AndroidView
import java.io.DataInputStream
import java.net.Socket
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

private const val MAX_VIDEO=4*1024*1024
private fun micros()=System.nanoTime()/1000
private data class Display(val ratio:Float=16f/9, val message:String="영상을 시작하고 있어요.",val stats:String="")

@Composable
internal fun VideoPanel(link:Link,epoch:Long,overlay:Boolean) {
    var screen by remember { mutableStateOf(Display()) }
    val player=remember { Player(link,epoch){ screen=it } }
    DisposableEffect(player) { onDispose { player.stop() } }
    Box(Modifier.fillMaxWidth().heightIn(min=160.dp,max=360.dp).aspectRatio(screen.ratio).background(Color.Black),contentAlignment=Alignment.Center) {
        AndroidView(factory={ ctx -> SurfaceView(ctx).also { it.holder.addCallback(player) } },
            modifier=Modifier.aspectRatio(screen.ratio))
        if(screen.message.isNotEmpty()) Box(Modifier.fillMaxSize().background(Color.Black),contentAlignment=Alignment.Center) {
            BasicText(screen.message,style=TextStyle(color=Color.White,fontSize=14.sp))
        } else if(overlay) BasicText(screen.stats,Modifier.align(Alignment.BottomStart)
            .background(Color(0xb0000000)).padding(6.dp),style=TextStyle(color=Color.White,fontSize=12.sp))
    }
}

private class Player(val link:Link,val epoch:Long,val display:(Display)->Unit): SurfaceHolder.Callback {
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
        fun active()=current===this && surface.isValid && link.endpoint(epoch)!=null
        fun update(d:Display,n:Int) { handler.post { if(current===this && attempt==n) display(d) } }
        fun play(){
            while(active()){
                val ep=link.endpoint(epoch) ?: break
                try {
                    ep.network.socketFactory.createSocket().use { transport ->
                        raw=transport
                        if(!active())return
                        ep.open(transport).use { tls ->
                            val channel=Channel(tls)
                            channel.send("hello","v" to 1,"channel" to "video","session" to ep.session,
                                "epoch" to epoch,"low" to (attempt>=3))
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
                            require((w==1280 && h==720)||(w==640 && h==360))
                            val sw=header.getInt("sw")
                            val sh=header.getInt("sh")
                            require(sw in 1..65536 && sh in 1..65536)
                            decode(input,offset,w,h,sw.toFloat()/sh,attempt)
                        }
                    }
                } catch(e:Exception) {
                    if(current!==this)return
                    attempt++
                    link.report=null
                    update(Display(message=if(attempt>4)"영상을 시작하지 못했어요." else "영상을 다시 시작하고 있어요."),attempt)
                    if(attempt>4)return
                    Thread.sleep(500)
                }
            }
            update(Display(message="영상이 중지됐어요."),attempt)
        }

        private fun decode(input:DataInputStream,offset:Long,w:Int,h:Int,ratio:Float,n:Int){
            val codec=MediaCodec.createDecoderByType("video/avc")
            val pending=ConcurrentHashMap<Long,LongArray>()
            val samples=ArrayList<LongArray>()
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
                    if(!shown){shown=true;display(Display(ratio,""))}
                    val correction=link.clockOffset ?: offset
                    samples.add(longArrayOf(f[1]-f[0],f[2]-f[1],f[3]-f[2],f[4]-f[3]-correction,
                        f[5]-f[4],rendered-f[5],rendered-f[0]-correction,f[6]))
                    val span=rendered-mark
                    if(span>=1_000_000 && samples.isNotEmpty()){
                        val r=LongArray(10)
                        for(i in 0..6)r[i]=samples.map{it[i]}.sorted()[samples.size/2].coerceAtLeast(0)
                        r[7]=samples.map{it[6]}.sorted()[(samples.size*95-1)/100].coerceAtLeast(0)
                        r[8]=(samples.size*1_000_000L+span/2)/span
                        r[9]=samples.sumOf{it[7]}*8000/span
                        link.report=epoch to r
                        val caption="가져오기 %d · 압축 %d · 전송 %d · 표시 %d ms\n%dp · 초당 %d장 · %.2f Mbps"
                            .format((r[0]+r[1])/1000,r[2]/1000,r[3]/1000,(r[4]+r[5])/1000,h,r[8],r[9]/1000.0)
                        display(Display(ratio,"",caption))
                        mark=rendered
                        samples.clear()
                    }
                },handler)
                codec.start()
                val info=MediaCodec.BufferInfo()
                val bytes=ByteArray(MAX_VIDEO)
                var seq=0L
                var lastOutput=micros()
                fun drain(timeout:Long){
                    var wait=timeout
                    while(active()){
                        val index=codec.dequeueOutputBuffer(info,wait)
                        if(index<0)break
                        if(info.size>0)lastOutput=micros()
                        pending[info.presentationTimeUs]?.set(5,lastOutput)
                        codec.releaseOutputBuffer(index,info.size>0 && active())
                        wait=0
                    }
                }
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
                        drain(1000)
                        check(micros()-start<2_000_000)
                        index=codec.dequeueInputBuffer(1000)
                    }
                    if(!active())return
                    codec.getInputBuffer(index)!!.apply {clear();put(bytes,0,length-48)}
                    codec.queueInputBuffer(index,0,length-48,pts,flag)
                    seq++
                    drain(3000)
                    check(micros()-lastOutput<3_000_000)
                }
            }finally{codec.release()}
        }
    }
}