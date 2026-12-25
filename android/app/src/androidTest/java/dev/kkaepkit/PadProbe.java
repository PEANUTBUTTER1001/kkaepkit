package dev.kkaepkit;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.MotionEvent;
import java.io.File;

// Q51 integration fixture. Dispatch only to the instrumented activity, never to other apps.
// Start manually, select the test PC and Mouse, then arm one named case from run-as.
public final class PadProbe extends Instrumentation {
    private Activity activity;
    private long down;
    @Override public void onCreate(Bundle args) { start(); }

    private void event(int action, int n, int x, int y) {
        runOnMainSync(() -> {
            if (!activity.hasWindowFocus()) return;
            long now = SystemClock.uptimeMillis();
            if (action == MotionEvent.ACTION_DOWN) down = now;
            MotionEvent.PointerProperties[] p = new MotionEvent.PointerProperties[n];
            MotionEvent.PointerCoords[] c = new MotionEvent.PointerCoords[n];
            for (int i=0;i<n;i++){
                p[i]=new MotionEvent.PointerProperties();
                p[i].id=i;
                p[i].toolType=MotionEvent.TOOL_TYPE_FINGER;
                c[i]=new MotionEvent.PointerCoords();
                c[i].x=x+90*i;
                c[i].y=y;
                c[i].pressure=1;
                c[i].size=0.1f;
            }
            MotionEvent e=MotionEvent.obtain(down,now,action,n,p,c,0,0,1,1,0,0,InputDevice.SOURCE_TOUCHSCREEN,0);
            try {activity.dispatchTouchEvent(e);} finally {e.recycle();}
        });
        SystemClock.sleep(18);
    }
    private void gesture(boolean two,int dx,int dy){
        int x=270,y=680;
        event(MotionEvent.ACTION_DOWN,1,x,y);
        if(two)event(MotionEvent.ACTION_POINTER_DOWN | (1<<8),2,x,y);
        if(dx!=0 || dy!=0)for(int i=1;i<=12;i++)event(MotionEvent.ACTION_MOVE,two?2:1,x+i*dx/12,y+i*dy/12);
        if(two)event(MotionEvent.ACTION_POINTER_UP | (1<<8),2,x+dx,y+dy);
        event(MotionEvent.ACTION_UP,1,x+dx,y+dy);
    }
    @Override public void onStart(){
        Intent intent=new Intent(getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        activity=startActivitySync(intent);
        File dir=getTargetContext().getCacheDir();
        for(int wait=0;wait<1800;wait++){
            SystemClock.sleep(200);
            for(String mode:new String[]{"left","right","double","wheel","move","end"}){
                File flag=new File(dir,"pad-probe-"+mode);
                if(!flag.delete())continue;
                if(mode.equals("end")){finish(Activity.RESULT_OK,new Bundle());return;}
                if(mode.equals("wheel")||mode.equals("move")){
                    boolean two=mode.equals("wheel");
                    for(int[] d:new int[][]{{64,0},{-64,0},{0,64},{0,-64}})gesture(two,d[0],d[1]);
                }else for(int i=0;i<20;i++){
                    gesture(mode.equals("right"),0,0);
                    if(mode.equals("double")){SystemClock.sleep(100);gesture(false,0,0);}
                    SystemClock.sleep(600);
                }
                android.util.Log.i("KkaepKitProbe",mode+" done");
            }
        }
        finish(Activity.RESULT_CANCELED,new Bundle());
    }
}
