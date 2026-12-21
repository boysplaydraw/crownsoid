package dev.crownsoid;

import android.os.SystemClock;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.view.*;
import android.hardware.input.InputManager;
import java.util.Arrays;
import static dev.crownsoid.Cloud.obj;

final class Input implements InputManager.InputDeviceListener {
    static native int keyboard(int key);
    static native int pad(int key);
    private final InputManager devices;
    private final Stream stream;
    private int device=-1,hat,buttons,videoW,videoH;
    private final int[] axes=new int[6];
    private float x=-1,y=-1;
    private long lastMoveTime;
    private float pendingNx=-1,pendingNy=-1,pendingDx,pendingDy;
    private boolean hasPendingMove;
    private static final int[] AXES={MotionEvent.AXIS_X,MotionEvent.AXIS_Y,MotionEvent.AXIS_LTRIGGER,
        MotionEvent.AXIS_Z,MotionEvent.AXIS_RZ,MotionEvent.AXIS_RTRIGGER};

    private final TouchControls controls;
    private boolean physical,registered,closed,fillScale;
    private boolean fingerMouse=true,fingerMouseWithPad=true,directClick=true,haptics=true,gamepadMouseMode;
    private boolean controllerRumble=true,startHeld;
    private float touchSensitivity=1.0f,deadzone=0.10f;
    private long lastWheelTime;
    Runnable onMouseModeToggle;
    void setVideoSize(int w,int h){if(w>0 && h>0){videoW=w;videoH=h;}}
    void setFillScale(boolean fill){this.fillScale=fill;}
    void setGamepadOptions(float deadzone,boolean rumble){
        this.deadzone=Math.max(0.03f,Math.min(0.30f,deadzone));
        this.controllerRumble=rumble;
        if(!rumble)rumble(0,0);
    }
    void rumble(int large,int small){
        try{
            InputDevice d=device>=0?devices.getInputDevice(device):null;
            Vibrator v=d!=null?d.getVibrator():null;
            if(v==null || !v.hasVibrator())return;
            if(!controllerRumble || (large<=0 && small<=0)){v.cancel();return;}
            int amp=Math.max(1,Math.min(255,Math.max(large,small)));
            v.vibrate(VibrationEffect.createOneShot(140,amp));
        }catch(RuntimeException ignored){}
    }
    void setTouchOptions(boolean fingerMouse,boolean fingerMouseWithPad,boolean directClick,float sensitivity,boolean haptics){
        this.fingerMouse=fingerMouse;
        this.fingerMouseWithPad=fingerMouseWithPad;
        this.directClick=directClick;
        this.touchSensitivity=Math.max(0.4f,Math.min(3.0f,sensitivity));
        this.haptics=haptics;
    }
    void setGamepadMouseMode(boolean on){
        this.gamepadMouseMode=on;
        if(on)neutral();
    }
    boolean isGamepadMouseMode(){return gamepadMouseMode;}
    static float[] mapPoint(float px,float py,int viewW,int viewH,int videoW,int videoH){
        return mapPoint(px,py,viewW,viewH,videoW,videoH,false);
    }
    static float[] mapPoint(float px,float py,int viewW,int viewH,int videoW,int videoH,boolean fill){
        float left=0,top=0,cw=Math.max(1,viewW),ch=Math.max(1,viewH);
        if(videoW>0 && videoH>0 && viewW>0 && viewH>0){
            float viewAspect=(float)viewW/viewH,vidAspect=(float)videoW/videoH;
            boolean fitHeight=fill?(viewAspect<vidAspect):(viewAspect>vidAspect);
            if(fitHeight){ch=viewH;cw=ch*vidAspect;left=(viewW-cw)/2f;top=0;}
            else{cw=viewW;ch=cw/vidAspect;left=0;top=(viewH-ch)/2f;}
        }
        float nx=Math.max(0f,Math.min(1f,(px-left)/cw));
        float ny=Math.max(0f,Math.min(1f,(py-top)/ch));
        return new float[]{nx,ny,cw,ch};
    }
    static int[] charToVk(char ch){
        switch(ch){
            case 'ç': ch='c'; break; case 'Ç': ch='C'; break;
            case 'ğ': ch='g'; break; case 'Ğ': ch='G'; break;
            case 'ı': ch='i'; break; case 'İ': ch='I'; break;
            case 'ö': ch='o'; break; case 'Ö': ch='O'; break;
            case 'ş': ch='s'; break; case 'Ş': ch='S'; break;
            case 'ü': ch='u'; break; case 'Ü': ch='U'; break;
        }
        if(ch>='a' && ch<='z')return new int[]{ch-'a'+65,0};
        if(ch>='A' && ch<='Z')return new int[]{ch-'A'+65,1};
        if(ch>='0' && ch<='9')return new int[]{ch,0};
        switch(ch){
            case ' ': return new int[]{32,0};
            case '\n': case '\r': return new int[]{13,0};
            case '\t': return new int[]{9,0};
            case '.': return new int[]{190,0};
            case ',': return new int[]{188,0};
            case '-': return new int[]{189,0};
            case '_': return new int[]{189,1};
            case '=': return new int[]{187,0};
            case '+': return new int[]{187,1};
            case '/': return new int[]{191,0};
            case '?': return new int[]{191,1};
            case ';': return new int[]{186,0};
            case ':': return new int[]{186,1};
            case '\'': return new int[]{222,0};
            case '"': return new int[]{222,1};
            case '[': return new int[]{219,0};
            case '{': return new int[]{219,1};
            case ']': return new int[]{221,0};
            case '}': return new int[]{221,1};
            case '\\': return new int[]{220,0};
            case '|': return new int[]{220,1};
            case '`': return new int[]{192,0};
            case '~': return new int[]{192,1};
            case '!': return new int[]{49,1};
            case '@': return new int[]{50,1};
            case '#': return new int[]{51,1};
            case '$': return new int[]{52,1};
            case '%': return new int[]{53,1};
            case '^': return new int[]{54,1};
            case '&': return new int[]{55,1};
            case '*': return new int[]{56,1};
            case '(': return new int[]{57,1};
            case ')': return new int[]{48,1};
            case '<': return new int[]{188,1};
            case '>': return new int[]{190,1};
            default: return null;
        }
    }
    static boolean canType(String text){
        if(text.isEmpty() || text.length()>128)return false;
        for(int i=0;i<text.length();i++){
            char c=text.charAt(i);
            if(c<32 || c>126 || charToVk(c)==null)return false;
        }
        return true;
    }
    void typeChar(char ch){
        int[] mapped=charToVk(ch);
        if(mapped==null)return;
        if(mapped[1]==1)virtualKey(160,true);
        keyPair(mapped[0]);
        if(mapped[1]==1)virtualKey(160,false);
    }
    static boolean hardware(InputManager devices){
        for(int id:devices.getInputDeviceIds()){
            InputDevice d=devices.getInputDevice(id);
            if(d!=null && TouchControls.externalControls(d.getSources(),d.getKeyboardType(),d.isVirtual()))return true;
        }
        return false;
    }
    Input(InputManager devices,Stream stream,TouchControls controls){
        System.loadLibrary("crown_input");
        this.devices=devices;
        this.stream=stream;
        this.controls=controls;
        stream.padReady=()->controls.post(this::updatePad);
        controls.bind(this);
        devices.registerInputDeviceListener(this,null);
        scan();
    }
    private void scan(){
        if(closed)return;
        int next=-1;
        for(int id:devices.getInputDeviceIds()){
            InputDevice d=devices.getInputDevice(id);
            if(d!=null && !d.isVirtual() && (d.supportsSource(InputDevice.SOURCE_GAMEPAD)||d.supportsSource(InputDevice.SOURCE_JOYSTICK))){
                next=id;break;
            }
        }
        boolean present=hardware(devices);
        if(next!=device || present!=physical){
            if(!controls.keyboardVisible())controls.show(!present);
            if(registered)neutral();
        }
        physical=present;
        device=next;
        updatePad();
    }
    void updatePad(){
        if(closed)return;
        boolean wanted=device>=0 || controls.padVisible();
        if(wanted && !registered){
            registered=true;
            Arrays.fill(axes,Integer.MIN_VALUE);
            hat=0;
            stream.input(obj("type","controller","action","connected","name","Crownsoid0"));
        }else if(!wanted && registered && stream.pad>=0)detach();
    }
    private void neutral(){
        if(stream.pad<0)return;
        for(int i=1;i<=10;i++)button(i,false);
        for(int i=0;i<6;i++)axis(i,i==2 || i==5?-1:0);
        hat(0);
    }
    void button(int button,boolean down){
        if(stream.pad<0)return;
        if(button<=10)stream.input(obj("type","controller","action","button","id",stream.pad,"button",button-1,"value",down?1:0));
        else if(button<=12)axis(button==11?2:5,down?1:-1);
        else {int mask=1<<(button-13);hat(down?hat|mask:hat&~mask);}
    }
    void stick(int first,float horizontal,float vertical){
        if(stream.pad>=0){
            axis(first,horizontal);axis(first+1,vertical);
        }
    }
    void virtualKey(int code,boolean down){
        stream.input(obj("type","keyboard","action","button","isPressed",down,"code",code));
    }
    void mouseButton(int button,boolean down){
        flushMouse();
        stream.input(obj("type","mouse","action","button","btn",button,"isPressed",down));
    }
    void wheel(int delta){
        flushMouse();
        stream.input(obj("type","mouse","action","wheel","deltaY",delta));
    }
    private void flushMouse(){
        if(!hasPendingMove)return;
        hasPendingMove=false;
        lastMoveTime=SystemClock.uptimeMillis();
        stream.input(obj("type","mouse","action","move","X",pendingNx,"Y",pendingNy,
            "offsetX",Math.round(pendingDx),"offsetY",Math.round(pendingDy),"isVisible",stream.visible));
        pendingDx=0;pendingDy=0;
    }
    private void queueMove(float nx,float ny,float dx,float dy){
        pendingNx=nx;pendingNy=ny;pendingDx+=dx;pendingDy+=dy;hasPendingMove=true;
        if(SystemClock.uptimeMillis()-lastMoveTime>=12)flushMouse();
    }
    private void detach(){
        registered=false;
        if(stream.pad>=0)stream.input(obj("type","controller","action","disconnected","id",stream.pad));
        stream.pad=-1;
    }
    void close(){rumble(0,0);releaseTouch();closed=true;stream.padReady=null;stream.rumbleListener=null;onMouseModeToggle=null;devices.unregisterInputDeviceListener(this);detach();}
    public void onInputDeviceAdded(int id){scan();}
    public void onInputDeviceChanged(int id){scan();}
    public void onInputDeviceRemoved(int id){scan();}
    boolean key(KeyEvent e){
        int action=e.getAction();
        if(action!=KeyEvent.ACTION_DOWN && action!=KeyEvent.ACTION_UP)return false;
        int k=e.getKeyCode();
        boolean down=action==KeyEvent.ACTION_DOWN;
        if(e.getRepeatCount()>0)return true;
        if(k==KeyEvent.KEYCODE_BUTTON_START)startHeld=down;
        if(down && startHeld && k==KeyEvent.KEYCODE_BUTTON_THUMBR && e.getDeviceId()==device && device>=0){
            setGamepadMouseMode(!gamepadMouseMode);
            Runnable cb=onMouseModeToggle;
            if(cb!=null)cb.run();
            return true;
        }
        int button=pad(k);
        if(e.getDeviceId()==device && device>=0 && button>0){
            if(gamepadMouseMode){
                if(button==1 || button==6){mouseButton(0,down);return true;}
                if(button==2 || button==5){mouseButton(2,down);return true;}
                if(down && (button==13 || button==15)){wheel(button==13?-1:1);return true;}
                return true;
            }
            button(button,down);
            return true;
        }
        int code=keyboard(k);
        if(code==0)return false;
        stream.input(obj("type","keyboard","action","button","isPressed",down,"code",code));
        return true;
    }
    void keyPair(int vk){
        for(boolean down:new boolean[]{true,false})
            stream.input(obj("type","keyboard","action","button","isPressed",down,"code",vk));
    }
    private void axis(int i,float value){
        int v=Math.round(Math.max(-1,Math.min(1,value))*32767);
        if(Math.abs((long)axes[i]-v)>250 || (v==0 && axes[i]!=0)){
            axes[i]=v;
            stream.input(obj("type","controller","action","axes","id",stream.pad,"axes",i,"value",v));
        }
    }
    private void hat(int h){
        if(h!=hat){
            hat=h;
            stream.input(obj("type","controller","action","pad","id",stream.pad,"hat",hat));
        }
    }
    private void syncMouseButtons(int state){
        int[] masks={MotionEvent.BUTTON_PRIMARY,MotionEvent.BUTTON_TERTIARY,MotionEvent.BUTTON_SECONDARY};
        int[] wire={0,1,2};
        for(int i=0;i<3;i++)if(((buttons^state)&masks[i])!=0)
            mouseButton(wire[i],(state&masks[i])!=0);
        buttons=state;
    }
    boolean capturedPointer(MotionEvent e){
        int a=e.getActionMasked();
        if(a==MotionEvent.ACTION_SCROLL){
            wheel(-(int)Math.signum(e.getAxisValue(MotionEvent.AXIS_VSCROLL)));
            return true;
        }
        float dx=e.getX(),dy=e.getY();
        if(dx!=0 || dy!=0){
            stream.input(obj("type","mouse","action","move","X",0.5f,"Y",0.5f,
                "offsetX",Math.round(dx),"offsetY",Math.round(dy),"isVisible",false));
        }
        syncMouseButtons(e.getButtonState());
        return true;
    }
    boolean motion(MotionEvent e,int width,int height,float density){
        if(e.isFromSource(InputDevice.SOURCE_JOYSTICK)){
            if(e.getDeviceId()!=device || stream.pad<0)return true;
            if(gamepadMouseMode){
                float rx=e.getAxisValue(MotionEvent.AXIS_Z),ry=e.getAxisValue(MotionEvent.AXIS_RZ);
                float lx=e.getAxisValue(MotionEvent.AXIS_X),ly=e.getAxisValue(MotionEvent.AXIS_Y);
                if(Math.abs(rx)<deadzone)rx=0;
                if(Math.abs(ry)<deadzone)ry=0;
                if(Math.abs(lx)<deadzone)lx=0;
                if(Math.abs(ly)<deadzone)ly=0;
                float mx=Math.abs(rx)>=Math.abs(lx)?rx:lx;
                float my=Math.abs(ry)>=Math.abs(ly)?ry:ly;
                if(mx!=0 || my!=0){
                    float speed=16f*touchSensitivity;
                    float nx=pendingNx>=0?Math.max(0f,Math.min(1f,pendingNx+mx*0.012f*touchSensitivity)):0.5f;
                    float ny=pendingNy>=0?Math.max(0f,Math.min(1f,pendingNy+my*0.012f*touchSensitivity)):0.5f;
                    queueMove(nx,ny,mx*speed,my*speed);
                }
                float wy=e.getAxisValue(MotionEvent.AXIS_HAT_Y);
                long nowMs=SystemClock.uptimeMillis();
                if(Math.abs(wy)>0.6f && nowMs-lastWheelTime>=120){
                    lastWheelTime=nowMs;
                    wheel(wy>0?1:-1);
                }
                return true;
            }
            for(int i=0;i<AXES.length;i++){
                float v=e.getAxisValue(AXES[i]);
                if(i==2 || i==5)v=Math.max(v,e.getAxisValue(i==2?MotionEvent.AXIS_BRAKE:MotionEvent.AXIS_GAS))*2-1;
                else if(Math.abs(v)<deadzone)v=0;
                axis(i,v);
            }
            float rx=e.getAxisValue(MotionEvent.AXIS_HAT_X),ry=e.getAxisValue(MotionEvent.AXIS_HAT_Y);
            hat((rx>.5?2:rx<-.5?8:0)|(ry>.5?4:ry<-.5?1:0));
            return true;
        }
        if((e.getSource()&InputDevice.SOURCE_CLASS_POINTER)==0 || width==0 || height==0)return false;
        int a=e.getActionMasked();
        if(a==MotionEvent.ACTION_SCROLL){
            wheel(-(int)Math.signum(e.getAxisValue(MotionEvent.AXIS_VSCROLL)));
            return true;
        }
        boolean touch=e.isFromSource(InputDevice.SOURCE_TOUCHSCREEN);
        if(touch && controls.keyboardVisible())return false;
        float px=e.getX(),py=e.getY();
        float[] mapped=mapPoint(px,py,width,height,videoW,videoH,fillScale);
        float scaleX=videoW>0?videoW/mapped[2]:1f;
        float scaleY=videoH>0?videoH/mapped[3]:1f;
        if(x<0 || (touch && a==MotionEvent.ACTION_DOWN)){x=px;y=py;}
        float dx=(px-x)*scaleX,dy=(py-y)*scaleY;
        x=px;y=py;
        if(touch){
            if(!fingerMouse)return false;
            if(controls.padVisible() && !fingerMouseWithPad)return false;
            if(a==MotionEvent.ACTION_DOWN){
                cancelTap();
                dragging=false;
                if(!insideVideo(px,py,width,height,mapped))return false;
                tapX=px;tapY=py;targetX=mapped[0];targetY=mapped[1];tap=true;
                if(controls.canEdit())controls.postDelayed(hold,ViewConfiguration.getLongPressTimeout());
            }else if(a==MotionEvent.ACTION_CANCEL || a==MotionEvent.ACTION_POINTER_DOWN || e.getPointerCount()>1){
                cancelTap();dragging=false;
            }else if(a==MotionEvent.ACTION_MOVE || a==MotionEvent.ACTION_UP){
                if(tap && Math.hypot(px-tapX,py-tapY)>ViewConfiguration.get(controls.getContext()).getScaledTouchSlop()){
                    cancelTap();dragging=true;
                }
                if(dragging && !controls.padVisible()){
                    queueMove(mapped[0],mapped[1],dx*touchSensitivity,dy*touchSensitivity);
                }
                if(a==MotionEvent.ACTION_UP){
                    if(tap && insideVideo(px,py,width,height,mapped)){
                        if(directClick)clickTarget();
                        else{mouseButton(0,true);mouseButton(0,false);}
                    }
                    flushMouse();cancelTap();dragging=false;
                }
            }
            return true;
        }
        queueMove(mapped[0],mapped[1],dx,dy);
        if(a==MotionEvent.ACTION_DOWN || a==MotionEvent.ACTION_UP ||
           a==MotionEvent.ACTION_BUTTON_PRESS || a==MotionEvent.ACTION_BUTTON_RELEASE){
            flushMouse();
            syncMouseButtons(a==MotionEvent.ACTION_CANCEL?0:e.getButtonState());
        }else if(a==MotionEvent.ACTION_MOVE || a==MotionEvent.ACTION_HOVER_MOVE){
            syncMouseButtons(e.getButtonState());
        }
        return true;
    }
    static boolean insideVideo(float x,float y,int w,int h,float[] mapped){
        float left=(w-mapped[2])/2f,top=(h-mapped[3])/2f;
        return x>=left && y>=top && x<left+mapped[2] && y<top+mapped[3];
    }
    static org.json.JSONObject absoluteMove(float x,float y){
        return obj("type","mouse","action","move","X",x,"Y",y,"offsetX",0,"offsetY",0,"isVisible",true);
    }
    private float tapX,tapY,targetX,targetY;
    private boolean dragging;
    private final Runnable hold=this::editAtTarget;
    private void editAtTarget(){
        if(!tap || closed)return;
        clickTarget();
        if(haptics)controls.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        controls.editTarget();
    }
    private void clickTarget(){
        cancelTap();
        // Absolute tap anchored at DOWN; do not replay finger jitter as relative movement.
        hasPendingMove=false;pendingDx=pendingDy=0;
        stream.input(absoluteMove(targetX,targetY));
        mouseButton(0,true);mouseButton(0,false);
    }
    private void cancelTap(){controls.removeCallbacks(hold);tap=false;}
    private boolean tap;
    void releaseTouch(){
        hasPendingMove=false;
        pendingDx=0;pendingDy=0;
        syncMouseButtons(0);
        cancelTap();dragging=false;x=y=-1;
    }
}
