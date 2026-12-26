package dev.kkaepkit

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*

@Composable
internal fun Locked(ink:Color,bg:Color,muted:Color){
    val icon=remember { PathParser().parsePathString("M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3").toPath() }
    Column(Modifier.fillMaxSize().background(bg).systemBarsPadding().verticalScroll(rememberScrollState())
        .padding(26.dp).semantics { liveRegion=LiveRegionMode.Polite },
        verticalArrangement=Arrangement.spacedBy(14.dp,Alignment.CenterVertically),
        horizontalAlignment=Alignment.CenterHorizontally){
        Canvas(Modifier.size(44.dp)){
            scale(size.width/24f,pivot=androidx.compose.ui.geometry.Offset.Zero){
                drawPath(icon,ink,style=Stroke(1.8f,cap=StrokeCap.Round,join=StrokeJoin.Round))
            }
        }
        BasicText("PC가 잠겨 있어요",style=TextStyle(color=ink,fontSize=21.sp,lineHeight=26.sp,
            fontWeight=FontWeight.Bold,textAlign=TextAlign.Center))
        BasicText("화면과 조작을 모두 멈췄어요.\nPC 잠금을 풀면 바로 이어져요.",
            style=TextStyle(color=muted,fontSize=14.5.sp,lineHeight=20.sp,textAlign=TextAlign.Center))
    }
}

@Composable
internal fun Offline(s:Screen,status:String,ink:Color,bg:Color,muted:Color,line:Color,
                     retry:()->Unit,leave:()->Unit){
    val inset=if(isSystemInDarkTheme())Color(0xff202a2f) else Color(0xffeef2f4)
    val shape=RoundedCornerShape(7.dp)
    @Composable fun action(name:String,primary:Boolean,click:()->Unit){
        BasicText(name,Modifier.heightIn(min=44.dp).background(if(primary)ink else bg,shape)
            .border(1.dp,if(primary)ink else line,shape).clickable(role=Role.Button,onClick=click)
            .padding(10.dp,12.dp),style=TextStyle(color=if(primary)bg else ink,fontSize=13.sp,
                fontWeight=FontWeight.SemiBold))
    }
    Column(Modifier.fillMaxSize().background(bg).systemBarsPadding()){
        Column(Modifier.fillMaxWidth().background(inset).padding(14.dp,10.dp),
            verticalArrangement=Arrangement.spacedBy(8.dp)){
            BasicText("연결이 끊겼어요. $status",Modifier.semantics { liveRegion=LiveRegionMode.Polite },
                style=TextStyle(color=ink,fontSize=13.sp,lineHeight=18.sp))
            if(s.message.isNotEmpty())BasicText(s.message,style=TextStyle(color=muted,fontSize=13.sp))
            FlowRow(horizontalArrangement=Arrangement.spacedBy(8.dp),verticalArrangement=Arrangement.spacedBy(8.dp)){
                action("지금 다시 연결",true,retry)
                action("다른 PC",false,leave)
            }
        }
        Box(Modifier.fillMaxWidth().fillMaxHeight(s.ratio/100f).background(Color.Black))
        if(s.buttons.isNotEmpty())Column(Modifier.verticalScroll(rememberScrollState()).padding(12.dp)){
            ButtonDeck(s,ink,bg,{false}){false}
        }
    }
}
