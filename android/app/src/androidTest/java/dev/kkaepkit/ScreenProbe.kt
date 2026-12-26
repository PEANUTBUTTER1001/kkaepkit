package dev.kkaepkit

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Bundle
import android.os.SystemClock
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.*
import java.io.File

// Synthetic fixtures only. No pairing, network, real input or changes to device settings.
class ScreenProbe:Instrumentation(){
    override fun onCreate(args:Bundle?)=start()

    override fun onStart(){
        val a=startActivitySync(Intent(targetContext,MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) as MainActivity
        val folder=File(targetContext.cacheDir,"r1-screens").apply{mkdirs()}
        val link=Link(targetContext){}
        val keys=listOf("저장","검색","실행","중지").mapIndexed { i,name ->
            Shortcut(name,i,i,2,0,1,1,true)
        }
        val fixture=Screen("online",mask=3,pad=true,revision=1,buttons=keys,
            task=BuildTask(1,"ok","Demo",true,1200,1400,"0"))
        val pc="10.0.2.2"
        val view=a.findViewById<android.view.View>(android.R.id.content)
        var count=0
        for(w in listOf(320,360,412))for(scale in listOf(1f,1.6f))for(dark in listOf(false,true)){
            for(mode in listOf("online","mouse","locked","offline","denied","empty","failed")){
                val ink=if(dark)Color(0xffeaf0f3) else Color(0xff131a1f)
                val bg=if(dark)Color(0xff151c20) else Color(0xfffbfcfd)
                val muted=if(dark)Color(0xffb4c0c7) else Color(0xff46535c)
                val line=if(dark)Color(0xff73828c) else Color(0xff7a8791)
                val bad=if(dark)Color(0xffff948a) else Color(0xffae231b)
                runOnMainSync {
                    a.setContent {
                        val config=Configuration(a.resources.configuration).apply{
                            uiMode=(uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or
                                (if(dark)Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)
                        }
                        CompositionLocalProvider(LocalDensity provides Density(1.5f,scale),LocalConfiguration provides config){
                            Box(Modifier.size(w.dp,700.dp).background(bg)){
                                when(mode){
                                    "locked"->Locked(ink,bg,muted)
                                    "offline"->{
                                        val off=fixture.copy(stage="offline",task=null,mask=0,
                                            buttons=keys.map{it.copy(available=false)})
                                        SessionShell(off,pc,false,ink,bg,muted,bad,{},{}) {
                                            Offline(off,"다시 연결하고 있어요 (3번째).",ink,bg,muted,line,{},{})
                                        }
                                    }
                                    else->{
                                        val screen=when(mode){
                                            "denied"->fixture.copy(mask=0,video="denied",task=null,buttons=emptyList())
                                            "empty"->fixture.copy(task=null,buttons=emptyList())
                                            "failed"->fixture.copy(task=fixture.task?.copy(state="fail",code="1"))
                                            else->fixture
                                        }
                                        Hybrid(link,screen,true,pc,ink,bg,muted,line,bad,mode=="mouse",{},{})
                                    }
                                }
                            }
                        }
                    }
                }
                waitForIdleSync()
                SystemClock.sleep(120)
                val image=Bitmap.createBitmap(w*3/2,1050,Bitmap.Config.ARGB_8888)
                runOnMainSync { view.draw(Canvas(image)) }
                File(folder,"$mode-$w-$scale-$dark.png").outputStream().use {
                    check(image.compress(Bitmap.CompressFormat.PNG,100,it))
                }
                image.recycle()
                count++
            }
        }
        runOnMainSync{ a.finish() }
        finish(Activity.RESULT_OK,Bundle().apply{ putInt("captures",count) })
    }
}
