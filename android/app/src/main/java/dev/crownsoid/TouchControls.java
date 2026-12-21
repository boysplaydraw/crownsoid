package dev.crownsoid;

import android.content.Context;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.hardware.input.InputManager;
import android.view.*;
import android.widget.*;
import java.util.*;
import java.util.function.Consumer;

final class TouchControls extends FrameLayout implements InputManager.InputDeviceListener {
    private final InputManager devices;
    private final Runnable menu,openIme,pip;
    private Runnable toggleHud;
    private final boolean systemKeys;
    void setHudToggle(Runnable r){this.toggleHud=r;}
    void editTarget(){if(systemKeys)openIme.run();}
    boolean canEdit(){return systemKeys;}
    private final Set<Runnable> releases=new HashSet<>();
    private Input input;
    private int mode;
    private boolean shown,closed,shiftOn,symOn,haptics=true;
    private float controlScale=1.0f;
    private static final int MINT=0xff65efd1,DARK=0xff081420;
    static boolean externalControls(int sources,int keyboardType,boolean virtual){
        if(virtual)return false;
        if(keyboardType==InputDevice.KEYBOARD_TYPE_ALPHABETIC)return true;
        for(int source:new int[]{InputDevice.SOURCE_GAMEPAD,InputDevice.SOURCE_JOYSTICK,
                InputDevice.SOURCE_MOUSE,InputDevice.SOURCE_TOUCHPAD})
            if((sources&source)==source)return true;
        return false;
    }
    static float stickScale(float dx,float dy){return Math.max(1,(float)Math.hypot(dx,dy));}
    TouchControls(Context context,InputManager devices,Runnable menu,Runnable openIme,boolean systemKeys,Runnable pip){
        super(context);
        this.devices=devices;this.menu=menu;this.openIme=openIme;this.systemKeys=systemKeys;this.pip=pip;
        if(systemKeys)mode=2;
        setMotionEventSplittingEnabled(true);
        devices.registerInputDeviceListener(this,null);
        detect();
    }
    void setInitialMode(int m){if(systemKeys)mode=(m==0)?0:2;}
    void setAppearance(float scale,boolean haptics){
        this.controlScale=Math.max(0.75f,Math.min(1.30f,scale));
        this.haptics=haptics;
    }
    private void detect(){
        if(!closed && input==null)show(!Input.hardware(devices));
    }
    public void onInputDeviceAdded(int id){detect();}
    public void onInputDeviceRemoved(int id){detect();}
    public void onInputDeviceChanged(int id){detect();}
    void bind(Input in){
        devices.unregisterInputDeviceListener(this);
        input=in;
        rebuild();
    }
    boolean padVisible(){return shown && mode==0;}
    boolean keyboardVisible(){return shown && mode==1;}
    boolean mouseVisible(){return shown && mode==2;}
    void show(boolean value){
        if(closed || shown==value)return;
        shown=value;
        rebuild();
    }
    void release(){
        for(Runnable up:new ArrayList<>(releases))up.run();
        releases.clear();
        if(input!=null)input.releaseTouch();
    }
    void openKeyboard(){
        if(closed)return;
        mode=1;
        shown=true;
        rebuild();
    }
    void close(){
        closed=true;symOn=false;shiftOn=false;release();
        if(input==null)devices.unregisterInputDeviceListener(this);
        input=null;removeAllViews();
    }
    @Override protected void onSizeChanged(int w,int h,int oldW,int oldH){
        super.onSizeChanged(w,h,oldW,oldH);
        post(this::rebuild);
    }
    @Override public void onWindowFocusChanged(boolean focus){
        super.onWindowFocusChanged(focus);
        if(!focus)release();
    }
    private int dp(float value){return Math.round(value*getResources().getDisplayMetrics().density);}
    private void place(View v,float cx,float cy,float w,float h){
        LayoutParams params=new LayoutParams(Math.round(w),Math.round(h));
        params.leftMargin=Math.round(cx-w/2);params.topMargin=Math.round(cy-h/2);
        params.gravity=Gravity.LEFT|Gravity.TOP;
        addView(v,params);
    }
    private GradientDrawable pill(int fill,int stroke,float radius){
        GradientDrawable shape=new GradientDrawable();
        shape.setColor(fill);
        if(stroke!=0)shape.setStroke(Math.max(1,dp(1)),stroke);
        shape.setCornerRadius(radius);
        return shape;
    }
    private TextView label(String caption,float x,float y,float w,float h,boolean round){
        return labelStyled(caption,x,y,w,h,round,0x77111924,0x88223044);
    }
    private TextView labelStyled(String caption,float x,float y,float w,float h,boolean round,int fill,int stroke){
        TextView v=new TextView(getContext());
        v.setText(caption);v.setGravity(Gravity.CENTER);v.setTextColor(Color.WHITE);
        v.setSingleLine();v.setTypeface(Typeface.DEFAULT_BOLD);
        v.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX,
            Math.min(dp(13),Math.min(h*.44f,w/(.68f*caption.length()+.7f))));
        v.setBackground(pill(fill,stroke,round?h/2:dp(7)));
        place(v,x,y,w,h);
        return v;
    }
    private void hold(TextView v,Consumer<Boolean> send){
        holdStyled(v,0x77111924,0x88223044,false,send);
    }
    private void holdStyled(TextView v,int baseFill,int baseStroke,boolean round,Consumer<Boolean> send){
        if(input==null)return;
        Runnable up=()->{
            v.setTextColor(Color.WHITE);
            v.setBackground(pill(baseFill,baseStroke,round?v.getLayoutParams().height/2f:dp(7)));
            send.accept(false);
        };
        v.setOnTouchListener((view,e)->{
            switch(e.getActionMasked()){
                case MotionEvent.ACTION_DOWN:
                    if(releases.add(up)){
                        if(haptics)v.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY);
                        v.setTextColor(DARK);
                        v.setBackground(pill(MINT,MINT,round?v.getLayoutParams().height/2f:dp(7)));
                        send.accept(true);
                    }
                    break;
                case MotionEvent.ACTION_UP:case MotionEvent.ACTION_CANCEL:
                    if(releases.remove(up))up.run();
                    break;
            }
            return true;
        });
    }
    private void pad(String caption,int code,float x,float y,float size){
        holdStyled(labelStyled(caption,x,y,size,size,true,0x77111924,0x88223044),0x77111924,0x88223044,true,down->input.button(code,down));
    }
    private void stick(int first,float x,float y,float diameter){
        FrameLayout base=new FrameLayout(getContext());
        GradientDrawable circle=new GradientDrawable();
        circle.setShape(GradientDrawable.OVAL);circle.setColor(0x55111924);
        circle.setStroke(Math.max(1,dp(1)),0x88223044);base.setBackground(circle);
        View knob=new View(getContext());
        GradientDrawable thumb=new GradientDrawable();thumb.setShape(GradientDrawable.OVAL);
        thumb.setColor(0xaa65efd1);knob.setBackground(thumb);
        int size=Math.round(diameter*.36f);
        base.addView(knob,new LayoutParams(size,size,Gravity.CENTER));
        Runnable up=()->{knob.setTranslationX(0);knob.setTranslationY(0);input.stick(first,0,0);};
        if(input!=null)base.setOnTouchListener((v,e)->{
            int a=e.getActionMasked();
            if(a==MotionEvent.ACTION_DOWN)releases.add(up);
            if(a==MotionEvent.ACTION_UP || a==MotionEvent.ACTION_CANCEL){
                if(releases.remove(up))up.run();
            }else if(releases.contains(up)){
                float radius=diameter*.3f;
                float dx=(e.getX()-diameter/2)/radius,dy=(e.getY()-diameter/2)/radius;
                float scale=stickScale(dx,dy);
                dx/=scale;dy/=scale;
                knob.setTranslationX(dx*radius);knob.setTranslationY(dy*radius);
                input.stick(first,dx,dy);
            }
            return true;
        });
        place(base,x,y,diameter,diameter);
    }
    private void gamepad(float w,float h){
        float u=Math.min(dp(46),Math.min(w/8.8f,(h-dp(44))/7.5f))*controlScale;
        float y=h-1.55f*u;
        stick(0,1.85f*u,y,2.65f*u);stick(3,w-1.85f*u,y,2.65f*u);
        String[] keys={"↑","→","↓","←","Y","B","A","X"};
        int[] codes={13,14,15,16,4,2,1,3};
        for(int i=0;i<8;i++){
            float x=i<4?1.85f*u:w-1.85f*u;
            pad(keys[i],codes[i],x+(i%4==1?.96f*u:i%4==3?-.96f*u:0),y-2.95f*u+(i%4==0?-.96f*u:i%4==2?.96f*u:0),u*.94f);
        }
        String[] shoulder={"LT","LB","L3","RT","RB","R3"};
        int[] buttons={11,5,9,12,6,10};
        for(int i=0;i<6;i++){
            float x=(.78f+1.2f*(i%3))*u;
            int code=buttons[i];
            holdStyled(labelStyled(shoulder[i],i<3?x:w-x,y-4.5f*u,1.12f*u,.8f*u,false,0x77111924,0x88223044),
                0x77111924,0x88223044,false,d->input.button(code,d));
        }
        float centerY=w>11*u?y:h-7.2f*u;
        if(centerY<dp(56))centerY=y;
        float size=Math.min(u*.9f,(w-6.8f*u)/2.2f);
        if(input!=null){
            pad("View",7,w/2-size*.58f,centerY,size);
            pad("Start",8,w/2+size*.58f,centerY,size);
        }
    }
    private void keyboard(float w,float h){
        float maxPanelH=Math.min(h*.44f,dp(220));
        float rowH=Math.max(dp(26),maxPanelH/5.15f);
        float panelH=rowH*5f+dp(10);
        float top=h-panelH;
        View bg=new View(getContext());
        bg.setBackground(pill(0xcc0c131c,0x77223044,dp(10)));
        place(bg,w/2,top+panelH/2,w-dp(8),panelH);
        String[] quick={"Sistem Klavyesi","Esc","Tab","Ctrl","Alt","Del","↑","↓","←","→"};
        int[] quickCodes={0,27,9,162,164,46,38,40,37,39};
        float qTotal=w-dp(16);
        float sysW=qTotal*.22f;
        float restW=(qTotal-sysW)/(quick.length-1);
        float qy=top+dp(5)+rowH*.5f;
        TextView sysBtn=labelStyled(quick[0],dp(8)+sysW/2,qy,sysW-dp(3),rowH-dp(3),false,0xcc12332e,0xbb65efd1);
        sysBtn.setTextColor(MINT);
        sysBtn.setOnClickListener(view->{if(openIme!=null)openIme.run();});
        float cursorX=dp(8)+sysW;
        for(int i=1;i<quick.length;i++){
            int code=quickCodes[i];
            float kw=restW;
            TextView v=labelStyled(quick[i],cursorX+kw/2,qy,kw-dp(2),rowH-dp(3),false,0x99111924,0x88223044);
            holdStyled(v,0x99111924,0x88223044,false,down->input.virtualKey(code,down));
            cursorX+=kw;
        }
        String[][] rows=symOn?new String[][]{
            {"!","@","#","$","%","^","&","*","(",")","⌫"},
            {"-","_","=","+","[","]","{","}",";",":"},
            {"'","\"",",",".","<",">","/","?","\\","Enter"},
            {"ABC","|","`","~","@",".","-","_","/","Boşluk"}
        }:new String[][]{
            {"1","2","3","4","5","6","7","8","9","0","⌫"},
            {"Q","W","E","R","T","Y","U","I","O","P"},
            {"A","S","D","F","G","H","J","K","L","Enter"},
            {"Shift","#@!","Z","X","C","V","B","N","M",".","Boşluk"}
        };
        int[][] codes=symOn?new int[][]{
            {0,0,0,0,0,0,0,0,0,0,8},
            {0,0,0,0,0,0,0,0,0,0},
            {0,0,0,0,0,0,0,0,0,13},
            {-1,0,0,0,0,0,0,0,0,32}
        }:new int[][]{
            {49,50,51,52,53,54,55,56,57,48,8},
            {81,87,69,82,84,89,85,73,79,80},
            {65,83,68,70,71,72,74,75,76,13},
            {160,-1,90,88,67,86,66,78,77,190,32}
        };
        for(int r=0;r<rows.length;r++){
            float ry=top+dp(5)+(r+1.5f)*rowH;
            int cols=rows[r].length;
            float unitW=(w-dp(16))/cols;
            for(int c=0;c<cols;c++){
                int code=codes[r][c];
                String raw=rows[r][c];
                float cx=dp(8)+(c+.5f)*unitW;
                if(code==160){
                    TextView shift=labelStyled(raw,cx,ry,unitW-dp(2),rowH-dp(3),false,
                        shiftOn?MINT:0x99111924,shiftOn?MINT:0x88223044);
                    shift.setTextColor(shiftOn?DARK:Color.WHITE);
                    shift.setOnClickListener(view->{
                        shiftOn=!shiftOn;
                        rebuild();
                    });
                }else if(code==-1){
                    TextView symBtn=labelStyled(raw,cx,ry,unitW-dp(2),rowH-dp(3),false,
                        symOn?MINT:0xcc12332e,symOn?MINT:0xbb65efd1);
                    symBtn.setTextColor(symOn?DARK:MINT);
                    symBtn.setOnClickListener(view->{
                        symOn=!symOn;
                        rebuild();
                    });
                }else if(symOn && code==0 && raw.length()==1){
                    int[] mapped=Input.charToVk(raw.charAt(0));
                    if(mapped==null)continue;
                    TextView v=labelStyled(raw,cx,ry,unitW-dp(2),rowH-dp(3),false,0x99111924,0x88223044);
                    holdStyled(v,0x99111924,0x88223044,false,down->{
                        if(down){
                            if(mapped[1]==1)input.virtualKey(160,true);
                            input.virtualKey(mapped[0],true);
                        }else{
                            input.virtualKey(mapped[0],false);
                            if(mapped[1]==1)input.virtualKey(160,false);
                        }
                    });
                }else{
                    boolean isLetter=code>=65 && code<=90;
                    String shownLabel=(!symOn && isLetter && !shiftOn)?raw.toLowerCase(java.util.Locale.ROOT):raw;
                    TextView v=labelStyled(shownLabel,cx,ry,unitW-dp(2),rowH-dp(3),false,0x99111924,0x88223044);
                    holdStyled(v,0x99111924,0x88223044,false,down->{
                        if(down && shiftOn && isLetter){
                            input.virtualKey(160,true);
                            input.virtualKey(code,true);
                        }else if(!down && shiftOn && isLetter){
                            input.virtualKey(code,false);
                            input.virtualKey(160,false);
                            shiftOn=false;
                            post(this::rebuild);
                        }else{
                            input.virtualKey(code,down);
                        }
                    });
                }
            }
        }
    }
    private void mouse(float w,float h){
        String[] names={"Sol","Sağ","↑","↓"};
        float barW=Math.min(w-dp(16),dp(280));
        float btnW=barW/names.length;
        float cy=h-dp(24);
        View bg=new View(getContext());
        bg.setBackground(pill(0xcc0c131c,0x88223044,dp(10)));
        place(bg,w/2,cy,barW+dp(6),dp(38));
        for(int i=0;i<names.length;i++){
            int k=i;
            TextView v=labelStyled(names[i],w/2+(i-1.5f)*btnW,cy,btnW-dp(4),dp(32),false,0x99111924,0x88223044);
            if(i<2)holdStyled(v,0x99111924,0x88223044,false,d->input.mouseButton(k==0?0:2,d));
            else v.setOnClickListener(view->input.wheel(k==2?-1:1));
        }
    }
    private void rebuild(){
        if(closed)return;
        release();removeAllViews();
        if(input!=null)input.updatePad();
        float w=getWidth(),h=getHeight();
        if(w<dp(160) || h<dp(150))return;
        if(input==null)return;
        if(!shown){
            TextView handle=labelStyled("☰",dp(24),dp(24),dp(32),dp(32),true,0xbb0c131c,0x88223044);
            handle.setOnClickListener(view->show(true));
            return;
        }
        java.util.List<String> toolList=new java.util.ArrayList<>(java.util.Arrays.asList("Pad","Klavye","Fare"));
        if(toggleHud!=null)toolList.add("FPS");
        toolList.add("Menü");
        toolList.add("Gizle");
        if(pip!=null)toolList.add("PiP");
        String[] tools=toolList.toArray(new String[0]);
        float step=Math.min(dp(58),(w-dp(16))/tools.length);
        float barW=step*tools.length+dp(6);
        View barBg=new View(getContext());
        barBg.setBackground(pill(0xcc0c131c,0x88223044,dp(9)));
        place(barBg,w/2,dp(21),barW,dp(34));
        for(int i=0;i<tools.length;i++){
            String lbl=tools[i];
            boolean active=(lbl.equals("Pad") && mode==0) || (lbl.equals("Klavye") && mode==1) || (lbl.equals("Fare") && mode==2);
            TextView v=labelStyled(lbl,w/2+(i-(tools.length-1)/2f)*step,dp(21),step-dp(3),dp(28),false,
                active?0xcc12332e:0x00000000,active?0xcc65efd1:0x00000000);
            if(active)v.setTextColor(MINT);
            v.setOnClickListener(view->{
                if("PiP".equals(lbl)){release();pip.run();}
                else if("FPS".equals(lbl)){if(toggleHud!=null)toggleHud.run();}
                else if("Klavye".equals(lbl) && systemKeys){release();openIme.run();}
                else if("Gizle".equals(lbl)){shiftOn=false;symOn=false;show(false);}
                else if("Menü".equals(lbl)){release();menu.run();}
                else {mode="Pad".equals(lbl)?0:("Klavye".equals(lbl)?1:2);rebuild();}
            });
        }
        if(mode==0)gamepad(w,h);
        if(mode==1)keyboard(w,h);
        if(mode==2)mouse(w,h);
    }
}
