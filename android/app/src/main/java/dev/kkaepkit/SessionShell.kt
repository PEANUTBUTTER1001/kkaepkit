package dev.kkaepkit

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.*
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

private const val Wifi="M3 9.5a13 13 0 0 1 18 0M6.3 13a8.2 8.2 0 0 1 11.4 0M9.6 16.4a3.6 3.6 0 0 1 4.8 0M12 19.6v.1"
private const val Off="M3 9.5a13 13 0 0 1 6-3.3M21 9.5a13 13 0 0 0-7-3.4M9.6 16.4a3.6 3.6 0 0 1 4.8 0M12 19.6v.1M4 3l16 18"
private const val Menu="M4 7h16M4 12h16M4 17h16"
private const val Monitor="M3 5h18v11H3zM9 20h6M12 16v4"
private const val Mouse="M12 3a6 6 0 0 0-6 6v6a6 6 0 0 0 12 0V9a6 6 0 0 0-6-6zM12 3v7"

@Composable
internal fun Glyph(data:String,tint:Color,sizeDp:Float=18f){
    val path=remember(data){PathParser().parsePathString(data).toPath()}
    Canvas(Modifier.size(sizeDp.dp)){
        scale(size.width/24f,pivot=androidx.compose.ui.geometry.Offset.Zero){
            drawPath(path,tint,style=Stroke(1.9f,cap=StrokeCap.Round,join=StrokeJoin.Round))
        }
    }
}

@Composable
internal fun SessionShell(s:Screen,address:String,mouse:Boolean,ink:Color,bg:Color,muted:Color,bad:Color,
                          select:(Boolean)->Unit,leave:()->Unit,content:@Composable ()->Unit){
    val dark=isSystemInDarkTheme()
    val line=if(dark)Color(0xff2b363c) else Color(0xffd2dadf)
    val online=s.stage=="online"
    var menu by remember(online){mutableStateOf(false)}
    Column(Modifier.fillMaxSize().background(bg).systemBarsPadding()){
        Row(Modifier.fillMaxWidth().padding(start=12.dp,end=2.dp).heightIn(min=44.dp),
            verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(7.dp)){
            Glyph(if(online)Wifi else Off,if(!online)bad else if(dark)Color(0xff62d491) else Color(0xff13693f))
            BasicText(address,Modifier.weight(1f).semantics { stateDescription=if(online)"연결됨" else "끊김" },
                maxLines=2,overflow=TextOverflow.Ellipsis,style=TextStyle(color=ink,fontSize=13.sp,fontWeight=FontWeight.Bold))
            Box(Modifier.size(44.dp).clickable(role=Role.Button){menu=true}
                .semantics {contentDescription="메뉴"},contentAlignment=Alignment.Center){Glyph(Menu,ink,20f)}
        }
        Box(Modifier.weight(1f).fillMaxWidth()){content()}
        Spacer(Modifier.fillMaxWidth().height(1.dp).background(line))
        Row(Modifier.fillMaxWidth().selectableGroup()){
            listOf("화면","마우스").forEachIndexed { i,name ->
                val active=(i==1)==mouse
                val color=if(active)ink else muted
                Box(Modifier.weight(1f).heightIn(min=48.dp).selectable(active,enabled=online,role=Role.Tab){
                    if(!active)select(i==1)
                },contentAlignment=Alignment.Center){
                    if(active)Spacer(Modifier.align(Alignment.TopCenter).fillMaxWidth().height(3.dp).background(ink))
                    Column(Modifier.padding(vertical=5.dp),horizontalAlignment=Alignment.CenterHorizontally,
                        verticalArrangement=Arrangement.spacedBy(2.dp)){
                        Glyph(if(i==0)Monitor else Mouse,color,16.2f)
                        BasicText(name,style=TextStyle(color=color,fontSize=12.sp,lineHeight=13.2.sp,fontWeight=FontWeight.SemiBold))
                    }
                }
            }
        }
    }
    if(menu)Dialog(onDismissRequest={menu=false},properties=DialogProperties(usePlatformDefaultWidth=false)){
        Box(Modifier.fillMaxSize(),contentAlignment=Alignment.BottomCenter){
            Spacer(Modifier.matchParentSize().clearAndSetSemantics {}.clickable { menu=false })
            Column(Modifier.fillMaxWidth().heightIn(min=1.dp).background(bg,RoundedCornerShape(topStart=16.dp,topEnd=16.dp))
                .verticalScroll(rememberScrollState()).padding(18.dp,18.dp,18.dp,22.dp)){
                Row(verticalAlignment=Alignment.CenterVertically){
                    BasicText(address,Modifier.weight(1f),style=TextStyle(color=ink,fontSize=18.sp,fontWeight=FontWeight.Bold))
                    Box(Modifier.size(44.dp).clickable(role=Role.Button){menu=false}.semantics {contentDescription="닫기"},
                        contentAlignment=Alignment.Center){Glyph("M6 6l12 12M18 6 6 18",ink)}
                }
                val permissions=listOfNotNull(if(s.mask and 1!=0)"화면 보기" else null,
                    if(s.mask and 2!=0)"조작" else null).joinToString(", ").ifEmpty{"없음"}
                for((name,value) in listOf("연결" to if(online)"Wi-Fi" else "끊김",
                    "허용된 기능" to if(online)permissions else "확인 안 됨")){
                    Spacer(Modifier.fillMaxWidth().height(1.dp).background(line))
                    FlowRow(Modifier.fillMaxWidth().heightIn(min=48.dp).padding(vertical=10.dp),
                        horizontalArrangement=Arrangement.SpaceBetween){
                        BasicText(name,style=TextStyle(color=muted,fontSize=14.5.sp))
                        BasicText(value,style=TextStyle(color=ink,fontSize=14.5.sp,fontWeight=FontWeight.Bold))
                    }
                }
                Box(Modifier.fillMaxWidth().heightIn(min=48.dp).border(1.dp,line,RoundedCornerShape(7.dp))
                    .clickable(role=Role.Button,onClick=leave),contentAlignment=Alignment.Center){
                    BasicText(if(online)"연결 끊기" else "다른 PC",style=TextStyle(color=bad,fontWeight=FontWeight.SemiBold))
                }
            }
        }
    }
}
