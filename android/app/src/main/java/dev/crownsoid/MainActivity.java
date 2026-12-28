package dev.crownsoid;

import android.app.*;
import android.content.pm.ActivityInfo;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.os.*;
import android.view.*;
import android.widget.*;
import android.graphics.*;
import android.graphics.drawable.*;
import android.content.*;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.hardware.input.InputManager;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.style.ForegroundColorSpan;
import android.text.style.StyleSpan;
import java.util.*;
import java.util.concurrent.*;
import org.json.JSONObject;
import org.webrtc.*;
import com.google.zxing.*;
import com.google.zxing.common.BitMatrix;
import static dev.crownsoid.Cloud.*;

public final class MainActivity extends Activity {
    private static final int BG=0xff080d14, SIDEBAR=0xff0c131c, CARD=0xff111924, CARD_HI=0xff172436,
        BORDER=0xff223044, DIVIDER=0xff1b2636, INK=0xfff2f6ff, SOFT=0xff9ab0c9, MUTED=0xff647892,
        MINT=0xff65efd1, MINT_BG=0xff12332e, DARK_INK=0xff081420, WARN=0xffffce6c, BLUE=0xff62b0ff,
        DANGER_BG=0xff381a1e, DANGER_FG=0xffff9b93;
    private static final int[] WIDTH={1280,1920,2560,3840},HEIGHT={720,1080,1440,2160},FPS={30,60,90,120},
        AUDIO_PCT={100,150,200,300},KB_LANG_WIN={1033,1055,1031},
        TOUCH_MODE_VALUES={0,2},TOUCH_ALPHAS={40,65,85,100},CONTROL_SCALES={85,100,115};
    private static final String[] CODECS={"H264","AV1","H265"},DECODERS={"Otomatik","Yazılım"},TABS={"Library","My Library","Install","Ayarlar"},
        SCALING_MODES={"Sığdır","Doldur"},
        HUD_POSITIONS={"Sağ üst","Sol üst","Sağ alt","Sol alt"},HUD_SIZES={"Küçük","Normal","Büyük"},
        HUD_STYLES={"Ayrıntılı","Tek satır"},ICE_MODES={"Otomatik","TURN Röle"},
        KB_LANG_NAMES={"EN-US","Türkçe Q","Deutsch"},KB_LANG_CODES={"en","tr","de"},
        DEADZONE_NAMES={"Dar (%6)","Normal (%10)","Geniş (%16)"},
        TOUCH_MODES={"Oyun kolu","Fare"},SORT_MODES={"Varsayılan","A → Z","Z → A"};
    private static final float[] DEADZONE_VALS={0.06f,0.10f,0.16f};
    private static final String REPO_URL="https://github.com/boysplaydraw/crownsoid";
    private final Handler ui=new Handler(Looper.getMainLooper());
    private final ExecutorService network=Executors.newSingleThreadExecutor();
    private final ExecutorService speedExecutor=Executors.newSingleThreadExecutor();
    private final Map<Integer,List<JSONObject>> cache=new HashMap<>();
    private final Set<Integer> partialLibraries=new HashSet<>();
    private final int[] positions=new int[3];
    private volatile int generation;
    enum SettingsTab {
        STREAM("Yayın"), CONTROL("Kontrol"), INTERFACE("Arayüz"), DIAGNOSTICS("Tanılama"), ABOUT("Hakkında");
        final String label;
        SettingsTab(String label){this.label=label;}
    }
    private SettingsTab settingsTab=SettingsTab.STREAM;
    private int tab,sortMode;
    private boolean favOnly;
    private long streamStartMs;
    private String search="",lastError="",lastHudRaw="Performans verileri bekleniyor…";
    private final List<String> storeFilters=new ArrayList<>();
    private Button sortChip,filterChip,favChip;
    private SpeedTest.Report speedReport;
    private String speedStatus="";
    private boolean speedRunning;
    private final ExecutorService updateExecutor=Executors.newSingleThreadExecutor();
    private final ExecutorService profileExecutor=Executors.newSingleThreadExecutor();
    private Cloud.Profile accountProfile;
    private boolean profileLoading;
    private Updater.ReleaseInfo availableUpdate;
    private List<Updater.ReleaseNotes> releaseChangelog=Collections.emptyList();
    private String updateStatus="";
    private boolean updateChecking,updateDownloading,startupUpdateChecked;
    private int updateProgress;
    private Runnable refreshUpdateUi;
    private Button updateAction;
    private java.io.File pendingUpdateFile;
    private Launch.Active activeGame;
    private Button resumeGame;
    private LinearLayout sessionBar;
    private void updateResume(){
        if(activeGame==null){sessionBar.setVisibility(View.GONE);return;}
        String name=activeGame.name;
        if(name.isEmpty())for(List<JSONObject> games:cache.values())
            for(JSONObject game:games)if(id(game)==activeGame.game)name=title(game);
        resumeGame.setText(name.isEmpty()?"Açık oyuna devam et":"Devam et  •  "+name);
        sessionBar.setVisibility(View.VISIBLE);
    }
    private Cloud cloud;
    private SharedPreferences prefs;
    private FrameLayout root;
    private LinearLayout page;
    private TextView status,hud;
    private ListView list;
    private Future<?> task;
    private boolean tv,overlay;
    private volatile boolean isStopped;
    private static boolean initialized;
    private String screen;
    private Launch launch;
    private Stream stream;
    private Input input;
    private TouchControls controls;
    private SurfaceViewRenderer video;
    private int streamW,streamH;
    private AlertDialog editor;
    private FrameLayout modal;
    private LinearLayout modalCard;
    private View uiFocus,modalReturnFocus;
    private int listRow=-1,heldDir;
    private boolean selectDown,startDown,l1Down,r1Down,startChordUsed;
    private TextView mouseBadge;
    private View cursorDot;
    private final Runnable startHoldMenu=()->{
        if("stream".equals(screen) && modal==null && startDown && !startChordUsed){
            startChordUsed=true;
            streamMenu();
        }
    };
    private final Runnable repeatMove=()->{
        if(heldDir!=0 && (modal!=null || (!"stream".equals(screen) && !"ending".equals(screen)))){
            navigateUi(heldDir);
            ui.postDelayed(this.repeatMove,115);
        }
    };
    private void stopRepeat(){
        heldDir=0;
        ui.removeCallbacks(repeatMove);
    }
    private UUID approvalId;
    private long approvalDeadline;
    private static final long APPROVAL_LIFETIME=300_000L;
    private WebView signIn;
    private LinearLayout approvalLayout;
    private void configureDevice(Configuration config){
        tv=(config.uiMode&Configuration.UI_MODE_TYPE_MASK)==Configuration.UI_MODE_TYPE_TELEVISION
            || getPackageManager().hasSystemFeature("android.software.leanback")
            || getPackageManager().hasSystemFeature("android.hardware.type.television");
        int orientation=tv?ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE:ActivityInfo.SCREEN_ORIENTATION_FULL_USER;
        if(getRequestedOrientation()!=orientation)setRequestedOrientation(orientation);
        if(approvalLayout==null)return;
        boolean stacked=!tv && config.orientation==Configuration.ORIENTATION_PORTRAIT;
        approvalLayout.setOrientation(stacked?LinearLayout.VERTICAL:LinearLayout.HORIZONTAL);
        for(int i=0;i<2;i++){
            float weight=i==0?2:3;
            approvalLayout.getChildAt(i).setLayoutParams(new LinearLayout.LayoutParams(
                stacked?-1:0,stacked?0:-1,weight));
        }
    }
    @Override public void onConfigurationChanged(Configuration config){
        super.onConfigurationChanged(config);
        configureDevice(config);
    }
    private void closeSignIn(){
        if(signIn==null)return;
        root.removeView(signIn);
        signIn.stopLoading();
        signIn.destroy();
        signIn=null;
        page.setVisibility(View.VISIBLE);
        android.webkit.CookieManager.getInstance().removeAllCookies(null);
        android.webkit.WebStorage.getInstance().deleteAllData();
    }
    private void showSignIn(){
        if(approvalId==null || approvalDeadline-SystemClock.elapsedRealtime()<60000){
            login();
        }
        try{
            signIn=new WebView(this);
            signIn.getSettings().setJavaScriptEnabled(true);
            signIn.getSettings().setDomStorageEnabled(true);
            signIn.getSettings().setAllowFileAccess(false);
            signIn.getSettings().setAllowContentAccess(false);
            signIn.setWebViewClient(new WebViewClient(){
                @Override public boolean shouldOverrideUrlLoading(WebView view,String url){
                    android.net.Uri uri=android.net.Uri.parse(url);
                    String host=uri.getHost();
                    return !"https".equals(uri.getScheme()) || host==null ||
                        !(host.equals("boosteroid.com") || host.endsWith(".boosteroid.com"));
                }
            });
            page.setVisibility(View.GONE);
            root.addView(signIn,-1,-1);
            signIn.requestFocus();
            signIn.loadUrl(approvalUrl(approvalId));
        }catch(RuntimeException unavailable){
            closeSignIn();
            openApproval();
        }
    }
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    private int pref(String key,int fallback){return prefs.getInt(key,fallback);}
    private int set(String k,int n){prefs.edit().putInt(k,n).apply();return n;}
    private void later(int g,Runnable f){ui.post(()->{if(g==generation && !isDestroyed())f.run();});}
    private AlertDialog authPrompt;
    private void signOut(){
        if(launch!=null)releaseGame();
        cloud.logout();accountProfile=null;profileLoading=false;activeGame=null;cache.clear();partialLibraries.clear();search="";Arrays.fill(positions,0);tab=0;login();
    }
    private void fetchAccountProfile(boolean force){
        if(!cloud.signedIn())return;
        if(!force && (profileLoading || (accountProfile!=null && accountProfile.loaded)))return;
        profileLoading=true;
        if("settings".equals(screen) && settingsTab==SettingsTab.ABOUT)settings();
        profileExecutor.execute(()->{
            Cloud.Profile loaded=cloud.fetchProfile();
            ui.post(()->{
                if(isDestroyed())return;
                accountProfile=loaded;
                profileLoading=false;
                if("settings".equals(screen))settings(updateAction!=null && uiFocus==updateAction);
            });
        });
    }
    private void authError(){
        if(authPrompt!=null && authPrompt.isShowing())return;
        if(launch!=null)releaseGame();
        if(!"library".equals(screen))library(false);
        authPrompt=new AlertDialog.Builder(this).setTitle("Oturum doğrulanamadı")
            .setMessage("Crownsoid üzerinden Boosteroid hesabına tekrar giriş yapabilirsin.")
            .setNegativeButton("Şimdi değil",null)
            .setPositiveButton("Tekrar giriş yap",(d,i)->signOut()).show();
    }
    private void errorAt(int g,Exception e){
        later(g,()->{
            if(e instanceof LoginRequired)authError();
            else{String msg=error(e);lastError=msg;status.setText(msg);}
        });
    }
    private TextView text(String s,int size,int color){
        TextView t=new TextView(this);
        t.setText(s);t.setTextSize(size);t.setTextColor(color);
        t.setPadding(dp(6),dp(4),dp(6),dp(4));
        return t;
    }
    private final class CrownLogoView extends View {
        private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path tri=new Path();
        CrownLogoView(){super(MainActivity.this);paint.setColor(MINT);paint.setStyle(Paint.Style.FILL);}
        @Override protected void onDraw(Canvas canvas){
            float w=getWidth(),h=getHeight();
            float sx=w/40f,sy=h/32f;
            float[][] tris={
                {2,6, 6,25, 20,19},
                {20,2, 6,25, 34,25},
                {38,6, 20,19, 34,25}
            };
            for(float[] t:tris){
                tri.reset();
                tri.moveTo(t[0]*sx,t[1]*sy);
                tri.lineTo(t[2]*sx,t[3]*sy);
                tri.lineTo(t[4]*sx,t[5]*sy);
                tri.close();
                canvas.drawPath(tri,paint);
            }
            canvas.drawRoundRect(7*sx,27.5f*sy,33*sx,30.5f*sy,1.5f*sy,1.5f*sy,paint);
        }
    }
    private LinearLayout brandRow(int iconDp,int titleSp){
        LinearLayout r=row();
        CrownLogoView logo=new CrownLogoView();
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(dp(iconDp),dp(Math.round(iconDp*0.8f)));
        lp.rightMargin=dp(8);
        r.addView(logo,lp);
        TextView name=new TextView(this);
        name.setText("Crownsoid");name.setTextSize(titleSp);name.setTextColor(INK);
        name.setTypeface(Typeface.DEFAULT_BOLD);
        r.addView(name);
        TextView dot=new TextView(this);
        dot.setText(".");dot.setTextSize(titleSp);dot.setTextColor(MINT);
        dot.setTypeface(Typeface.DEFAULT_BOLD);
        r.addView(dot);
        return r;
    }
    private LinearLayout eyebrow(String caption){
        LinearLayout r=row();
        View bar=new View(this);
        bar.setBackground(box(MINT,0,2));
        LinearLayout.LayoutParams bp=new LinearLayout.LayoutParams(dp(20),dp(2));
        bp.rightMargin=dp(8);
        r.addView(bar,bp);
        TextView label=new TextView(this);
        label.setText(caption);label.setTextSize(11);label.setTextColor(MINT);
        label.setTypeface(Typeface.DEFAULT_BOLD);label.setLetterSpacing(0.1f);
        r.addView(label);
        return r;
    }
    private View liveDot(int color){
        View dot=new View(this);
        GradientDrawable d=new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);d.setColor(color);
        dot.setBackground(d);
        return dot;
    }
    private TextView badge(String caption,int fill,int fg){
        TextView b=new TextView(this);
        b.setText(caption);b.setTextSize(11);b.setTextColor(fg);
        b.setTypeface(Typeface.DEFAULT_BOLD);
        b.setSingleLine();b.setEllipsize(android.text.TextUtils.TruncateAt.END);
        b.setPadding(dp(8),dp(2),dp(8),dp(2));
        b.setBackground(box(fill,fill==MINT_BG?0xff1f5950:BORDER,6));
        return b;
    }
    private GradientDrawable box(int color){
        return box(color,0,10);
    }
    private GradientDrawable box(int fill,int stroke,int radiusDp){
        GradientDrawable d=new GradientDrawable();
        d.setCornerRadius(dp(radiusDp));d.setColor(fill);
        if(stroke!=0)d.setStroke(Math.max(1,dp(1)),stroke);
        return d;
    }
    private GradientDrawable box(int fill,int stroke,int radiusDp,int strokeDp){
        GradientDrawable d=new GradientDrawable();
        d.setCornerRadius(dp(radiusDp));d.setColor(fill);
        if(stroke!=0)d.setStroke(Math.max(1,dp(strokeDp)),stroke);
        return d;
    }
    private GradientDrawable cardBox(){
        return box(CARD,BORDER,14);
    }
    private GradientDrawable rowHighlight(){
        return box(CARD_HI,MINT,12,2);
    }
    private StateListDrawable focusHighlight(){
        StateListDrawable d=new StateListDrawable();
        GradientDrawable focus=box(CARD_HI,MINT,10,2);
        d.addState(new int[]{android.R.attr.state_selected},focus);
        d.addState(new int[]{android.R.attr.state_focused},focus);
        d.addState(new int[]{},box(0x00000000,0,10));
        return d;
    }
    static int stickDirection(float x,float y,float hx,float hy){
        float ax=Math.abs(hx)>0.5f || Math.abs(hy)>0.5f?hx:x;
        float ay=Math.abs(hx)>0.5f || Math.abs(hy)>0.5f?hy:y;
        if(Math.abs(ax)>=Math.abs(ay))return ax<-0.55f?KeyEvent.KEYCODE_DPAD_LEFT:ax>0.55f?KeyEvent.KEYCODE_DPAD_RIGHT:0;
        return ay<-0.55f?KeyEvent.KEYCODE_DPAD_UP:ay>0.55f?KeyEvent.KEYCODE_DPAD_DOWN:0;
    }
    static int heldDirection(int held,float x,float y,float hx,float hy){
        int dir=stickDirection(x,y,hx,hy);
        if(dir!=0)return dir;
        // Avoid restarting the repeat delay when the stick jitters near the threshold.
        if(held==KeyEvent.KEYCODE_DPAD_UP && y<-.35f)return held;
        if(held==KeyEvent.KEYCODE_DPAD_DOWN && y>.35f)return held;
        return 0;
    }
    private void setUiFocus(View target){
        if(uiFocus!=null && uiFocus!=target)uiFocus.setSelected(false);
        uiFocus=target;
        if(target!=null){
            target.setSelected(true);
            target.requestFocus();
            if(target.getWidth()>0 && target.getHeight()>0)
                target.requestRectangleOnScreen(new Rect(0,0,target.getWidth(),target.getHeight()),false);
            if(target==list && list!=null && list.getCount()>0){
                if(listRow<0)listRow=Math.max(0,Math.min(positions[tab],list.getCount()-1));
                else listRow=Math.min(listRow,list.getCount()-1);
                scrollListRow();
            }
        }
        if(target!=list)paintListFocus();
    }
    private void paintListFocus(){
        if(list==null)return;
        int first=list.getFirstVisiblePosition();
        for(int i=0;i<list.getChildCount();i++){
            View child=list.getChildAt(i);
            if(child instanceof GameCard)((GameCard)child).highlight(uiFocus==list && first+i==listRow);
        }
    }
    static int rowOffset(int top,int rowHeight,int viewport){
        return Math.max(0,Math.min(top,viewport-rowHeight));
    }
    private void scrollListRow(){
        if(list==null || listRow<0 || listRow>=list.getCount())return;
        positions[tab]=listRow;
        int first=list.getFirstVisiblePosition();
        int height=list.getHeight()-list.getPaddingTop()-list.getPaddingBottom();
        View child=list.getChildAt(listRow-first);
        int offset=0;
        if(child!=null){
            offset=rowOffset(child.getTop()-list.getPaddingTop(),child.getHeight(),height);
        }else if(listRow>first && list.getChildCount()>0){
            offset=Math.max(0,height-list.getChildAt(0).getHeight());
        }
        // Preserve the current viewport until the selected card crosses an edge.
        if(child==null || child.getTop()-list.getPaddingTop()!=offset)
            list.setSelectionFromTop(listRow,offset);
        paintListFocus();
    }
    private void collectTargets(View v,List<View> out){
        if(v==null || v.getVisibility()!=View.VISIBLE)return;
        if(v instanceof ListView){
            if(((ListView)v).getCount()>0)out.add(v);
            return;
        }
        if(v instanceof Button || v instanceof CompoundButton || v instanceof SeekBar || v instanceof EditText){
            out.add(v);
            return;
        }
        if(v instanceof ViewGroup){
            ViewGroup g=(ViewGroup)v;
            for(int i=0;i<g.getChildCount();i++)collectTargets(g.getChildAt(i),out);
        }
    }
    private void navigateUi(int dir){
        View container=modal!=null?modalCard:page;
        if(container==null || (modal==null && ("stream".equals(screen) || "ending".equals(screen) || signIn!=null)))return;
        List<View> targets=new ArrayList<>();
        collectTargets(container,targets);
        if(targets.isEmpty())return;
        if(uiFocus==null || !targets.contains(uiFocus)){
            if(modal==null && "library".equals(screen) && list!=null && targets.contains(list)){
                listRow=Math.max(0,Math.min(positions[tab],list.getCount()-1));
                setUiFocus(list);
                if(dir!=KeyEvent.KEYCODE_DPAD_UP && dir!=KeyEvent.KEYCODE_DPAD_DOWN)return;
            }else {setUiFocus(targets.get(0));return;}
        }
        if(uiFocus==list && list!=null && list.getCount()>0){
            if(dir==KeyEvent.KEYCODE_DPAD_DOWN){
                if(listRow<list.getCount()-1){
                    listRow++;
                    scrollListRow();
                }
                return;
            }
            if(dir==KeyEvent.KEYCODE_DPAD_UP && listRow>0){
                listRow--;
                scrollListRow();
                return;
            }
            if(dir==KeyEvent.KEYCODE_DPAD_LEFT || dir==KeyEvent.KEYCODE_DPAD_RIGHT)return;
        }
        if(uiFocus instanceof SeekBar){
            SeekBar sb=(SeekBar)uiFocus;
            if(dir==KeyEvent.KEYCODE_DPAD_LEFT){sb.setProgress(Math.max(1,sb.getProgress()-5));return;}
            if(dir==KeyEvent.KEYCODE_DPAD_RIGHT){sb.setProgress(Math.min(100,sb.getProgress()+5));return;}
        }
        int[] curLoc=new int[2],candLoc=new int[2];
        uiFocus.getLocationOnScreen(curLoc);
        float cx=curLoc[0]+uiFocus.getWidth()/2f,cy=curLoc[1]+uiFocus.getHeight()/2f;
        View best=null;
        double bestScore=Double.MAX_VALUE;
        for(View cand:targets){
            if(cand==uiFocus)continue;
            cand.getLocationOnScreen(candLoc);
            float tx=candLoc[0]+cand.getWidth()/2f,ty=candLoc[1]+cand.getHeight()/2f;
            float dx=tx-cx,dy=ty-cy;
            double primary,cross;
            switch(dir){
                case KeyEvent.KEYCODE_DPAD_UP:if(dy>=-4)continue;primary=-dy;cross=Math.abs(dx);break;
                case KeyEvent.KEYCODE_DPAD_DOWN:if(dy<=4)continue;primary=dy;cross=Math.abs(dx);break;
                case KeyEvent.KEYCODE_DPAD_LEFT:if(dx>=-4)continue;primary=-dx;cross=Math.abs(dy);break;
                case KeyEvent.KEYCODE_DPAD_RIGHT:if(dx<=4)continue;primary=dx;cross=Math.abs(dy);break;
                default:continue;
            }
            double score=primary+3.0*cross;
            if(score<bestScore){bestScore=score;best=cand;}
        }
        if(best==null && (dir==KeyEvent.KEYCODE_DPAD_UP || dir==KeyEvent.KEYCODE_DPAD_DOWN)){
            int idx=targets.indexOf(uiFocus);
            int next=dir==KeyEvent.KEYCODE_DPAD_DOWN?idx+1:idx-1;
            if(next>=0 && next<targets.size())best=targets.get(next);
        }
        if(best!=null){
            if(best==list && dir==KeyEvent.KEYCODE_DPAD_DOWN && list.getCount()>0)
                listRow=Math.max(0,Math.min(positions[tab],list.getCount()-1));
            setUiFocus(best);
        }
    }
    private boolean activateUi(){
        if(uiFocus==null || !uiFocus.isShown()){
            navigateUi(KeyEvent.KEYCODE_DPAD_DOWN);
            return true;
        }
        if(uiFocus==list && list!=null && listRow>=0 && listRow<list.getCount()){
            remember();positions[tab]=listRow;detail((JSONObject)list.getItemAtPosition(listRow));
            return true;
        }
        if(uiFocus instanceof CompoundButton){((CompoundButton)uiFocus).toggle();return true;}
        if(uiFocus instanceof Button){uiFocus.performClick();return true;}
        if(uiFocus instanceof EditText){
            uiFocus.requestFocus();
            getSystemService(android.view.inputmethod.InputMethodManager.class).showSoftInput(uiFocus,0);
            return true;
        }
        return true;
    }
    private Button styledButton(String label,int fill,int border,int pressed,int focusFill,int focusBorder,int fg,boolean bold,Runnable fn){
        Button b=new Button(this);
        b.setText(label);b.setTextSize(tv?14:13);b.setAllCaps(false);
        b.setTypeface(bold?Typeface.DEFAULT_BOLD:Typeface.DEFAULT);
        b.setMinWidth(0);b.setMinimumWidth(0);b.setMinHeight(dp(tv?40:38));b.setMinimumHeight(dp(tv?40:38));
        b.setPadding(dp(12),dp(6),dp(12),dp(6));b.setTextColor(fg);b.setFocusable(true);
        StateListDrawable d=new StateListDrawable();
        d.addState(new int[]{android.R.attr.state_pressed},box(pressed,focusBorder,10));
        d.addState(new int[]{android.R.attr.state_selected},box(focusFill,focusBorder,10,2));
        d.addState(new int[]{android.R.attr.state_focused},box(focusFill,focusBorder,10,2));
        d.addState(new int[]{},box(fill,border,10));
        b.setBackground(d);
        b.setOnClickListener(v->fn.run());
        return b;
    }
    private Button button(String label,Runnable fn){
        return styledButton(label,CARD,BORDER,MINT_BG,CARD_HI,MINT,INK,false,fn);
    }
    private Button primaryButton(String label,Runnable fn){
        return styledButton(label,MINT,MINT,0xff4ac9ad,0xff89f6da,0xff2d8a7b,DARK_INK,true,fn);
    }
    private Button dangerButton(String label,Runnable fn){
        return styledButton(label,DANGER_BG,0xff6e2b33,0xff4f2127,0xff4b2228,DANGER_FG,DANGER_FG,true,fn);
    }
    private void styleChip(Button b,boolean active){
        b.setTextColor(active?MINT:SOFT);
        b.setTypeface(active?Typeface.DEFAULT_BOLD:Typeface.DEFAULT);
        StateListDrawable d=new StateListDrawable();
        d.addState(new int[]{android.R.attr.state_pressed},box(MINT_BG,MINT,9));
        d.addState(new int[]{android.R.attr.state_selected},box(active?MINT_BG:CARD_HI,MINT,9,2));
        d.addState(new int[]{android.R.attr.state_focused},box(active?MINT_BG:CARD_HI,MINT,9,2));
        d.addState(new int[]{},box(active?MINT_BG:SIDEBAR,active?MINT:BORDER,9));
        b.setBackground(d);
    }
    private Button chipButton(String label,boolean active,Runnable fn){
        Button b=new Button(this);
        b.setText(label);b.setTextSize(tv?13:12);b.setAllCaps(false);
        b.setMinWidth(0);b.setMinimumWidth(0);b.setMinHeight(dp(tv?38:34));b.setMinimumHeight(dp(tv?38:34));
        b.setPadding(dp(10),dp(4),dp(10),dp(4));b.setFocusable(true);
        styleChip(b,active);
        b.setOnClickListener(v->fn.run());
        return b;
    }
    private LinearLayout row(){
        LinearLayout r=new LinearLayout(this);r.setGravity(Gravity.CENTER_VERTICAL);return r;
    }
    private void cell(LinearLayout r,View v){
        LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(0,-2,1);p.setMargins(dp(3),dp(3),dp(3),dp(3));r.addView(v,p);
    }
    private int reset(String name){
        generation++;
        refreshUpdateUi=null;
        updateAction=null;
        if(task!=null)task.cancel(true);
        modalReturnFocus=null;
        closeSignIn();closeModal();approvalLayout=null;
        uiFocus=null;listRow=-1;stopRepeat();
        screen=name;list=null;
        root.removeAllViews();
        page=new LinearLayout(this);page.setOrientation(LinearLayout.VERTICAL);
        int margin=dp(tv?24:10);
        page.setPadding(margin,dp(tv?14:6),margin,dp(tv?14:6));
        root.addView(page,-1,-1);
        status=text("",12,SOFT);
        return generation;
    }
    private void fullscreen(){
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY |
            View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION |
            View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }
    @Override public void onWindowFocusChanged(boolean on){super.onWindowFocusChanged(on);if(on)fullscreen();}
    @Override protected void onCreate(Bundle bundle){
        super.onCreate(bundle);
        setVolumeControlStream(android.media.AudioManager.STREAM_MUSIC);
        configureDevice(getResources().getConfiguration());
        prefs=getSharedPreferences("settings",0);cloud=new Cloud(this);
        root=new FrameLayout(this);root.setBackgroundColor(BG);setContentView(root);fullscreen();
        int g=reset("start");
        page.setGravity(Gravity.CENTER);
        page.addView(brandRow(34,28),new LinearLayout.LayoutParams(-2,-2));
        ProgressBar spin=new ProgressBar(this);
        spin.getIndeterminateDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        LinearLayout.LayoutParams sp=new LinearLayout.LayoutParams(dp(38),dp(38));
        sp.topMargin=dp(18);sp.bottomMargin=dp(10);
        page.addView(spin,sp);
        TextView hint=text("Oturum kontrol ediliyor…",13,SOFT);
        hint.setGravity(Gravity.CENTER);
        page.addView(hint);
        task=network.submit(()->{
            try{cloud.restore();}catch(Exception ignored){}
            later(g,()->{
                if(cloud.signedIn()){tab=clampIndex(pref("launch_tab",0),3,0);library(false);return;}
                if(bundle!=null && bundle.containsKey("approvalId")){
                    long remaining=bundle.getLong("approvalDeadline")-SystemClock.elapsedRealtime();
                    if(remaining>0 && remaining<=APPROVAL_LIFETIME){
                        login(UUID.fromString(bundle.getString("approvalId")),bundle.getLong("approvalDeadline"),false);
                        return;
                    }
                }
                login();
            });
        });
    }
    @Override protected void onSaveInstanceState(Bundle out){
        super.onSaveInstanceState(out);
        if("login".equals(screen) && approvalId!=null && approvalDeadline>SystemClock.elapsedRealtime()){
            out.putString("approvalId",approvalId.toString());
            out.putLong("approvalDeadline",approvalDeadline);
        }
    }
    private void openApproval(){
        if(approvalDeadline<=SystemClock.elapsedRealtime()){
            login(UUID.randomUUID(),SystemClock.elapsedRealtime()+APPROVAL_LIFETIME,true);
            return;
        }
        try{
            Intent intent=new Intent(Intent.ACTION_VIEW,android.net.Uri.parse(approvalUrl(approvalId)));
            intent.addCategory(Intent.CATEGORY_BROWSABLE);
            startActivity(intent);
            status.setText("Boosteroid’de onayladıktan sonra Crownsoid’e dön.");
        }catch(ActivityNotFoundException | SecurityException e){
            status.setText("Bağlantıyı açacak uygulama yok. QR kodunu başka cihazla tara.");
        }
    }
    private void login(){
        login(UUID.randomUUID(),SystemClock.elapsedRealtime()+APPROVAL_LIFETIME,false);
    }
    private void login(UUID id,long until,boolean openLink){
        if(cloud.signedIn()){library(false);return;}
        int g=reset("login");
        approvalId=id;approvalDeadline=until;
        LinearLayout r=row();
        r.setGravity(Gravity.CENTER);
        page.addView(r,new LinearLayout.LayoutParams(-1,0,1));

        LinearLayout qrSlot=new LinearLayout(this);
        qrSlot.setOrientation(LinearLayout.VERTICAL);
        qrSlot.setGravity(Gravity.CENTER);
        qrSlot.setPadding(dp(10),dp(10),dp(10),dp(10));
        LinearLayout qrCard=new LinearLayout(this);
        qrCard.setOrientation(LinearLayout.VERTICAL);
        qrCard.setGravity(Gravity.CENTER);
        qrCard.setBackground(cardBox());
        qrCard.setPadding(dp(14),dp(14),dp(14),dp(12));
        FrameLayout qrWrap=new FrameLayout(this);
        qrWrap.setBackground(box(Color.WHITE,0,14));
        qrWrap.setPadding(dp(10),dp(10),dp(10),dp(10));
        ImageView qr=new ImageView(this);qr.setContentDescription("Boosteroid giriş kodu");
        qr.setAdjustViewBounds(true);qr.setScaleType(ImageView.ScaleType.FIT_CENTER);
        qrWrap.addView(qr,new FrameLayout.LayoutParams(-1,-1,Gravity.CENTER));
        qrCard.addView(qrWrap,new LinearLayout.LayoutParams(-1,0,1));
        TextView domain=text("cloud.boosteroid.com",12,MUTED);
        domain.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams dpDomain=new LinearLayout.LayoutParams(-2,-2);
        dpDomain.topMargin=dp(8);
        qrCard.addView(domain,dpDomain);
        qrSlot.addView(qrCard,new LinearLayout.LayoutParams(-1,-1));
        r.addView(qrSlot,new LinearLayout.LayoutParams(0,-1,2));

        ScrollView scroll=new ScrollView(this);
        scroll.setFillViewport(true);
        r.addView(scroll,new LinearLayout.LayoutParams(0,-1,3));
        approvalLayout=r;configureDevice(getResources().getConfiguration());
        LinearLayout infoWrap=new LinearLayout(this);
        infoWrap.setOrientation(LinearLayout.VERTICAL);
        infoWrap.setGravity(Gravity.CENTER_VERTICAL);
        infoWrap.setPadding(dp(12),dp(10),dp(12),dp(10));
        scroll.addView(infoWrap);
        LinearLayout info=new LinearLayout(this);
        info.setOrientation(LinearLayout.VERTICAL);
        info.setBackground(cardBox());
        info.setPadding(dp(18),dp(18),dp(18),dp(16));
        infoWrap.addView(info,new LinearLayout.LayoutParams(-1,-2));
        info.addView(brandRow(28,22));
        LinearLayout eye=eyebrow("BOOSTEROID");
        LinearLayout.LayoutParams ep=new LinearLayout.LayoutParams(-2,-2);
        ep.topMargin=dp(12);
        info.addView(eye,ep);
        TextView heading=text("Boosteroid’e giriş yap",22,INK);
        heading.setTypeface(Typeface.DEFAULT_BOLD);
        heading.setPadding(0,dp(4),0,dp(4));
        info.addView(heading);
        TextView desc=text("QR kodunu tara veya bu cihazda Boosteroid’i aç. E-posta ve şifreni yalnızca cloud.boosteroid.com üzerinde gir.",13,SOFT);
        desc.setPadding(0,0,0,dp(12));
        desc.setLineSpacing(0,1.2f);
        info.addView(desc);
        Button direct=primaryButton("E-posta ve şifre ile giriş",this::showSignIn);
        info.addView(direct,new LinearLayout.LayoutParams(-1,-2));
        Button link=button("Tarayıcıda giriş yap",this::openApproval);
        LinearLayout.LayoutParams lpLink=new LinearLayout.LayoutParams(-1,-2);
        lpLink.topMargin=dp(8);info.addView(link,lpLink);
        Button renew=button("Yeni kod oluştur",this::login);
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);
        params.topMargin=dp(8);info.addView(renew,params);
        direct.requestFocus();
        LinearLayout statusLine=row();
        LinearLayout.LayoutParams slp=new LinearLayout.LayoutParams(-1,-2);
        slp.topMargin=dp(12);
        LinearLayout.LayoutParams dotP=new LinearLayout.LayoutParams(dp(8),dp(8));
        dotP.rightMargin=dp(8);
        statusLine.addView(liveDot(MINT),dotP);
        status.setTextColor(MINT);
        status.setPadding(0,0,0,0);
        statusLine.addView(status,new LinearLayout.LayoutParams(0,-2,1));
        info.addView(statusLine,slp);
        status.setText("Onay bekleniyor…");
        task=network.submit(()->{
            try{
                BitMatrix mat=new MultiFormatWriter().encode(approvalUrl(id),BarcodeFormat.QR_CODE,640,640);
                Bitmap image=Bitmap.createBitmap(640,640,Bitmap.Config.RGB_565);
                for(int y=0;y<640;y++)for(int x=0;x<640;x++)image.setPixel(x,y,mat.get(x,y)?Color.BLACK:Color.WHITE);
                later(g,()->qr.setImageBitmap(image));
            }catch(Exception e){
                later(g,()->status.setText("QR oluşturulamadı. Bu cihazda giriş yapabilirsin."));
            }
            try{
                while(generation==g && SystemClock.elapsedRealtime()<until){
                    Thread.sleep(3000);
                    if(generation!=g || SystemClock.elapsedRealtime()>=until)break;
                    try{
                        if(cloud.poll(id.toString(),()->generation==g && SystemClock.elapsedRealtime()<until)){
                            later(g,()->{approvalId=null;tab=clampIndex(pref("launch_tab",0),3,0);library(false);});return;
                        }
                    }catch(java.io.IOException offline){
                        later(g,()->status.setText("Bağlantı bekleniyor. Tekrar denenecek…"));
                    }
                }
                later(g,()->{closeSignIn();qr.setImageDrawable(null);status.setText("Süre doldu. Yeni kod oluştur veya giriş yap.");});
            }catch(Exception e){
                later(g,()->{closeSignIn();approvalDeadline=0;qr.setImageDrawable(null);status.setText(error(e));});
            }
        });
        if(openLink)openApproval();
    }
    private void library(boolean focusList){
        int g=reset("library");
        LinearLayout nav=row();
        nav.setBackground(box(SIDEBAR,BORDER,12));
        nav.setPadding(dp(6),dp(5),dp(6),dp(5));
        boolean wide=tv || getResources().getConfiguration().screenWidthDp>=600;
        if(wide){
            LinearLayout brand=brandRow(24,17);
            brand.setPadding(dp(6),0,dp(10),0);
            nav.addView(brand);
        }
        LinearLayout.LayoutParams navP=new LinearLayout.LayoutParams(-1,-2);
        navP.bottomMargin=dp(6);
        page.addView(nav,navP);
        for(int i=0;i<TABS.length;i++){
            int n=i;
            boolean active=tab==n;
            Button b=chipButton(TABS[i],active,()->{
                if(n==3)settings();
                else{remember();if(tab!=n)storeFilters.clear();tab=n;library(true);}
            });
            cell(nav,b);
            if(active)b.requestFocus();
        }
        resumeGame=primaryButton("Açık oyuna devam et",()->{
            if(activeGame!=null)startGame(activeGame.game,activeGame.session);
        });
        sessionBar=row();
        sessionBar.setBackground(box(MINT_BG,MINT,12));
        sessionBar.setPadding(dp(10),dp(6),dp(8),dp(6));
        LinearLayout.LayoutParams dotLp=new LinearLayout.LayoutParams(dp(9),dp(9));
        dotLp.rightMargin=dp(8);
        sessionBar.addView(liveDot(MINT),dotLp);
        LinearLayout.LayoutParams resLp=new LinearLayout.LayoutParams(0,-2,1);
        resLp.rightMargin=dp(6);
        sessionBar.addView(resumeGame,resLp);
        sessionBar.addView(dangerButton("Sonlandır",()->{
            if(activeGame!=null)confirmEnd(activeGame.game,activeGame.session);
        }),new LinearLayout.LayoutParams(-2,-2));
        LinearLayout.LayoutParams sbP=new LinearLayout.LayoutParams(-1,-2);
        sbP.bottomMargin=dp(6);
        page.addView(sessionBar,sbP);
        updateResume();
        if(!startupUpdateChecked){
            startupUpdateChecked=true;
            if(prefs.getBoolean("auto_update",true))checkForUpdates(true);
        }
        fetchAccountProfile(false);
        addUpdateBanner();
        LinearLayout searchBar=row();
        searchBar.setBackground(box(CARD,BORDER,10));
        searchBar.setPadding(dp(8),dp(2),dp(4),dp(2));
        TextView mag=text("⌕",16,MUTED);
        mag.setPadding(dp(2),0,dp(4),0);
        searchBar.addView(mag);
        EditText query=new EditText(this);
        query.setHint("Oyun ara…");query.setSingleLine(true);query.setText(search);
        query.setBackground(focusHighlight());query.setPadding(dp(8),dp(6),dp(8),dp(6));
        query.setTextSize(13);
        query.setTextColor(INK);query.setHintTextColor(MUTED);
        query.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);
        query.setOnEditorActionListener((v,action,event)->{
            getSystemService(android.view.inputmethod.InputMethodManager.class).hideSoftInputFromWindow(v.getWindowToken(),0);
            if(list.getCount()>0)setUiFocus(list);
            return true;
        });
        query.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void afterTextChanged(android.text.Editable s){}
            public void onTextChanged(CharSequence s,int start,int before,int count){
                if(g!=generation)return;
                search=s.toString();
                Arrays.fill(positions,0);
                if(cache.containsKey(tab))show(cache.get(tab),false);
            }
        });
        cell(searchBar,query);
        Button clearBtn=styledButton("×",0xff182435,BORDER,CARD_HI,CARD_HI,MINT,SOFT,true,()->query.setText(""));
        clearBtn.setMinimumHeight(dp(32));clearBtn.setMinHeight(dp(32));
        clearBtn.setPadding(dp(8),dp(2),dp(8),dp(2));
        searchBar.addView(clearBtn,new LinearLayout.LayoutParams(dp(36),-2));
        LinearLayout.LayoutParams qP=new LinearLayout.LayoutParams(-1,-2);
        qP.bottomMargin=dp(4);
        page.addView(searchBar,qP);
        LinearLayout filterRow=row();
        sortChip=chipButton("Sırala: "+SORT_MODES[sortMode]+" ▾",sortMode!=0,()->{
            showPickerModal("Sıralama seç",SORT_MODES,null,sortMode,picked->{
                sortMode=picked;
                positions[tab]=0;
                if(cache.containsKey(tab))show(cache.get(tab),false);
                else if(sortChip!=null){sortChip.setText("Sırala: "+SORT_MODES[sortMode]+" ▾");styleChip(sortChip,sortMode!=0);}
            },sortChip);
        });
        filterChip=chipButton("Mağaza: "+storeFilterLabel(storeFilters)+" ▾",!storeFilters.isEmpty(),()->{
            List<JSONObject> src=cache.get(tab);
            List<String> stores=src!=null?collectStores(src):Collections.emptyList();
            showStoreFilterModal(src,stores,filterChip);
        });
        favChip=chipButton("★ Favoriler",favOnly,()->{
            favOnly=!favOnly;
            positions[tab]=0;
            styleChip(favChip,favOnly);
            if(cache.containsKey(tab))show(cache.get(tab),false);
        });
        sortChip.setPadding(dp(3),dp(4),dp(3),dp(4));
        cell(filterRow,sortChip);
        cell(filterRow,filterChip);
        cell(filterRow,favChip);
        LinearLayout.LayoutParams fp=new LinearLayout.LayoutParams(-1,-2);
        fp.bottomMargin=dp(4);
        page.addView(filterRow,fp);
        status.setTextSize(12);status.setTextColor(SOFT);
        status.setTypeface(Typeface.DEFAULT_BOLD);
        status.setPadding(dp(4),dp(2),dp(4),dp(4));
        page.addView(status);
        list=new ListView(this);list.setDivider(new ColorDrawable(Color.TRANSPARENT));list.setDividerHeight(dp(7));
        list.setOnScrollListener(new AbsListView.OnScrollListener(){
            private boolean scrolling;
            public void onScrollStateChanged(AbsListView v,int state){
                scrolling=state!=SCROLL_STATE_IDLE;
                if(state==SCROLL_STATE_TOUCH_SCROLL && v==list){stopRepeat();setUiFocus(null);}
            }
            public void onScroll(AbsListView v,int first,int visible,int total){
                if(scrolling && v==list && uiFocus!=list && visible>0 && (listRow<first || listRow>=first+visible)){
                    positions[tab]=listRow=first;
                }
            }
        });
        list.setSelector(box(0x00000000));list.setDrawSelectorOnTop(false);
        list.setOnItemClickListener((parent,v,pos,id)->{remember();positions[tab]=pos;detail((JSONObject)parent.getItemAtPosition(pos));});
        page.addView(list,new LinearLayout.LayoutParams(-1,0,1));
        if(cache.containsKey(tab))show(cache.get(tab),focusList);
        if(!isStopped)refreshActive(g);
        sync(g,tab,focusList);
    }
    private void addUpdateBanner(){
        LinearLayout banner=row();
        banner.setBackground(box(MINT_BG,MINT,12));
        banner.setPadding(dp(10),dp(6),dp(8),dp(6));
        TextView label=text("",13,MINT);
        label.setTypeface(Typeface.DEFAULT_BOLD);
        banner.addView(label,new LinearLayout.LayoutParams(0,-2,1));
        banner.addView(primaryButton("Güncelle",()->settings(true)),new LinearLayout.LayoutParams(-2,-2));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
        lp.bottomMargin=dp(6);
        page.addView(banner,lp);
        // Showing the banner must not cancel and restart the library sync.
        refreshUpdateUi=()->{
            banner.setVisibility(availableUpdate==null?View.GONE:View.VISIBLE);
            if(availableUpdate!=null)label.setText(updateDownloading?
                "İndiriliyor… %"+updateProgress:"Yeni sürüm hazır: "+availableUpdate.tag);
        };
        refreshUpdateUi.run();
    }
    private void refreshActive(int g){
        network.execute(()->{
            if(g!=generation)return;
            try{
                Launch.Active current=Launch.current(cloud::call);
                later(g,()->{activeGame=current;updateResume();});
            }catch(Exception e){
                errorAt(g,e);
            }
        });
    }
    private void remember(){
        if(list==null || list.getCount()==0)return;
        if(uiFocus==list && listRow>=0)positions[tab]=Math.min(listRow,list.getCount()-1);
        else positions[tab]=Math.max(0,list.getSelectedItemPosition()>=0?list.getSelectedItemPosition():list.getFirstVisiblePosition());
    }
    private void sync(int g,int active,boolean focusList){
        if(g!=generation)return;
        if(isStopped){ui.postDelayed(()->sync(g,active,focusList),15000);return;}
        if(list.getCount()==0)status.setText("Kütüphane eşitleniyor…");
        boolean coldStart=!cache.containsKey(active);
        task=network.submit(()->{
            try{
                List<JSONObject> games=cloud.library(active,coldStart?first->later(g,()->{
                    partialLibraries.add(active);
                    cache.put(active,first);
                    show(first,!queryFocused() && focusList);
                }):null);
                later(g,()->{
                    remember();
                    partialLibraries.remove(active);
                    cache.put(active,games);
                    updateResume();
                    show(games,!queryFocused() && (focusList || list.hasFocus()));
                });
            }catch(Exception e){errorAt(g,e);}
            later(g,()->ui.postDelayed(()->sync(g,active,false),60000));
        });
    }
    private boolean queryFocused(){return getCurrentFocus() instanceof EditText;}
    static String normalizeTitle(String value){
        return java.text.Normalizer.normalize(value.trim().toLowerCase(Locale.ROOT),java.text.Normalizer.Form.NFD)
            .replaceAll("\\p{M}+","").replace('ı','i');
    }
    private static final String[] STORE_KEYS={
        "store","stores","storeName","store_name","storeTitle","store_title","gameStore","game_store",
        "gameStores","game_stores","applicationStore","application_store","launcher","launchers",
        "launcherName","launcher_name","platform","platforms","platformName","platform_name",
        "gamePlatform","game_platform","distribution","distributions","provider","providers",
        "retailer","retailers","drm","client","clients","vendor","marketplace"
    };
    private static final String[] STORE_HINT_KEYS={
        "storeIcon","store_icon","launcherIcon","launcher_icon","platformIcon","platform_icon",
        "icons","badges","tags","labels"
    };
    private static String matchKnownStoreExact(String raw){
        if(raw==null)return null;
        String norm=raw.trim().toLowerCase(Locale.ROOT).replace('_',' ').replace('-',' ').replaceAll("\\s+"," ").trim();
        switch(norm){
            case "steam": return "Steam";
            case "epic": case "epic games": case "epic games store": case "epicgames": case "egs": return "Epic Games";
            case "rockstar": case "rockstar games": case "rockstar launcher": case "rockstar games launcher":
            case "rockstar social club": case "social club": case "rgl": return "Rockstar Games Launcher";
            case "ubisoft": case "ubisoft connect": case "ubisoft+": case "ubisoft plus": case "uplay": return "Ubisoft Connect";
            case "ea": case "ea app": case "ea play": case "eaapp": case "electronic arts": case "origin": return "EA App";
            case "xbox": case "xbox app": case "xbox game pass": case "xbox live":
            case "microsoft": case "microsoft store": case "ms store": case "windows store": return "Xbox";
            case "battle.net": case "battlenet": case "battle net": case "blizzard": case "blizzard battle.net": return "Battle.net";
            case "wargaming": case "wargaming.net": case "wgc": return "Wargaming";
            case "riot": case "riot games": case "riot client": return "Riot Games";
            case "gog": case "gog.com": case "gog galaxy": return "GOG";
            case "standalone": return "Standalone";
            default: return null;
        }
    }
    private static boolean hasAsciiWord(String haystack,String needle){
        int nLen=needle.length();
        if(nLen==0 || haystack.length()<nLen)return false;
        int idx=0;
        while((idx=haystack.indexOf(needle,idx))>=0){
            boolean leftOk=idx==0 || !Character.isLetterOrDigit(haystack.charAt(idx-1));
            int end=idx+nLen;
            boolean rightOk=end==haystack.length() || !Character.isLetterOrDigit(haystack.charAt(end));
            if(leftOk && rightOk)return true;
            idx++;
        }
        return false;
    }
    private static String matchKnownStoreToken(String raw){
        String exact=matchKnownStoreExact(raw);
        if(exact!=null)return exact;
        if(raw==null)return null;
        String low=raw.trim().toLowerCase(Locale.ROOT);
        if(low.isEmpty())return null;
        String[][] pats={
            {"rockstar","Rockstar Games Launcher"},{"social club","Rockstar Games Launcher"},
            {"ubisoft","Ubisoft Connect"},{"uplay","Ubisoft Connect"},
            {"battle.net","Battle.net"},{"battlenet","Battle.net"},{"blizzard","Battle.net"},
            {"wargaming","Wargaming"},{"epicgames","Epic Games"},{"epic games","Epic Games"},
            {"epic","Epic Games"},{"steam","Steam"},
            {"ea-app","EA App"},{"ea_app","EA App"},{"eaapp","EA App"},{"ea app","EA App"},{"ea play","EA App"},{"origin","EA App"},
            {"microsoft store","Xbox"},{"ms-store","Xbox"},{"xbox","Xbox"},
            {"riot","Riot Games"},{"gog","GOG"}
        };
        for(String[] pair:pats)if(hasAsciiWord(low,pair[0]))return pair[1];
        return null;
    }
    static String canonicalStore(String raw){
        if(raw==null)return "";
        String cleaned=raw.replaceAll("\\s+"," ").trim();
        if(cleaned.isEmpty())return "";
        String known=matchKnownStoreExact(cleaned);
        if(known!=null)return known;
        String low=cleaned.toLowerCase(Locale.ROOT);
        if(low.startsWith("http://") || low.startsWith("https://") || low.startsWith("//")){
            String fromUrl=matchKnownStoreToken(low);
            return fromUrl!=null?fromUrl:"";
        }
        if(cleaned.matches("\\d+"))return "";
        return cleaned;
    }
    private static void addUniqueStore(List<String> out,String candidate){
        if(candidate==null || candidate.isEmpty())return;
        for(String old:out)if(old.equalsIgnoreCase(candidate))return;
        out.add(candidate);
    }
    private static List<String> splitStoreString(String raw){
        List<String> out=new ArrayList<>();
        if(raw==null || raw.isEmpty())return out;
        for(String part:raw.split("[,;|]")){
            for(String piece:part.split(" / ")){
                addUniqueStore(out,canonicalStore(piece));
            }
        }
        return out;
    }
    private static void collectExplicitStores(Object val,List<String> out,int depth){
        if(val==null || val==JSONObject.NULL || depth>2 || out.size()>=12)return;
        if(val instanceof String){
            for(String item:splitStoreString((String)val))addUniqueStore(out,item);
            return;
        }
        if(val instanceof org.json.JSONArray){
            org.json.JSONArray arr=(org.json.JSONArray)val;
            for(int i=0;i<Math.min(16,arr.length());i++)collectExplicitStores(arr.opt(i),out,depth+1);
            return;
        }
        if(val instanceof JSONObject){
            JSONObject obj=(JSONObject)val;
            boolean found=false;
            for(String k:new String[]{"name","title","displayName","label","storeName","platformName","launcherName","slug","code","key"}){
                String s=obj.optString(k,"");
                if(!s.isEmpty()){
                    List<String> items=splitStoreString(s);
                    if(!items.isEmpty()){
                        found=true;
                        for(String item:items)addUniqueStore(out,item);
                        break;
                    }
                }
            }
            if(!found){
                for(String k:new String[]{"icon","logo","image","url"}){
                    String known=matchKnownStoreToken(obj.optString(k,""));
                    if(known!=null){addUniqueStore(out,known);break;}
                }
            }
        }
    }
    private static void collectHintStores(Object val,List<String> out,int depth){
        if(val==null || val==JSONObject.NULL || depth>2 || out.size()>=8)return;
        if(val instanceof String){
            String known=matchKnownStoreToken((String)val);
            if(known!=null)addUniqueStore(out,known);
            return;
        }
        if(val instanceof org.json.JSONArray){
            org.json.JSONArray arr=(org.json.JSONArray)val;
            for(int i=0;i<Math.min(16,arr.length());i++)collectHintStores(arr.opt(i),out,depth+1);
            return;
        }
        if(val instanceof JSONObject){
            JSONObject obj=(JSONObject)val;
            for(String k:new String[]{"name","title","slug","icon","logo","image","url","label"}){
                if(obj.has(k))collectHintStores(obj.opt(k),out,depth+1);
            }
        }
    }
    private static void storesFromTitleOrSlug(JSONObject game,List<String> out){
        String t=title(game);
        if(!t.isEmpty()){
            char[][] pairs={{'(',')'},{'[',']'}};
            for(char[] p:pairs){
                int pos=0;
                while(pos<t.length()){
                    int open=t.indexOf(p[0],pos);
                    if(open<0)break;
                    int close=t.indexOf(p[1],open+1);
                    if(close<0)break;
                    String inner=t.substring(open+1,close);
                    String known=matchKnownStoreExact(inner);
                    if(known==null)known=matchKnownStoreToken(inner);
                    if(known!=null)addUniqueStore(out,known);
                    pos=close+1;
                }
            }
            for(String sep:new String[]{" - "," | "}){
                int idx=t.lastIndexOf(sep);
                if(idx>=0){
                    String known=matchKnownStoreExact(t.substring(idx+sep.length()));
                    if(known!=null)addUniqueStore(out,known);
                }
            }
        }
        if(!out.isEmpty())return;
        String slug=game.optString("slug","").toLowerCase(Locale.ROOT);
        if(!slug.isEmpty()){
            String[][] toks={
                {"rockstar","Rockstar Games Launcher"},{"ubisoft","Ubisoft Connect"},{"uplay","Ubisoft Connect"},
                {"battlenet","Battle.net"},{"battle-net","Battle.net"},{"blizzard","Battle.net"},
                {"wargaming","Wargaming"},{"epic","Epic Games"},{"steam","Steam"},{"xbox","Xbox"},
                {"origin","EA App"},{"ea-app","EA App"},{"ea_app","EA App"},{"riot","Riot Games"},{"gog","GOG"}
            };
            for(String[] pair:toks)if(hasAsciiWord(slug,pair[0]))addUniqueStore(out,pair[1]);
        }
    }
    static List<String> gameStores(JSONObject game){
        List<String> out=new ArrayList<>();
        if(game==null)return out;
        for(String k:STORE_KEYS)if(game.has(k) && !game.isNull(k))collectExplicitStores(game.opt(k),out,0);
        if(out.isEmpty()){
            for(String k:STORE_HINT_KEYS)if(game.has(k) && !game.isNull(k))collectHintStores(game.opt(k),out,0);
        }
        if(out.isEmpty())storesFromTitleOrSlug(game,out);
        return out;
    }
    static String gameStore(JSONObject game){
        List<String> list=gameStores(game);
        if(list.isEmpty())return "";
        StringBuilder sb=new StringBuilder();
        for(int i=0;i<list.size();i++){if(i>0)sb.append(", ");sb.append(list.get(i));}
        return sb.toString();
    }
    static String storeFilterLabel(List<String> filters){
        if(filters==null || filters.isEmpty())return "Tümü";
        if(filters.size()==1)return filters.get(0);
        return filters.size()+" mağaza";
    }
    static List<String> collectStores(List<JSONObject> source){
        List<String> stores=new ArrayList<>();
        for(JSONObject game:source){
            for(String s:gameStores(game))addUniqueStore(stores,s);
        }
        stores.sort((a,b)->a.toLowerCase(Locale.ROOT).compareTo(b.toLowerCase(Locale.ROOT)));
        return stores;
    }
    static List<JSONObject> filterAndSortGames(List<JSONObject> source,String search,String storeFilter,int sortMode){
        List<String> list=storeFilter==null || storeFilter.trim().isEmpty()
            ?Collections.emptyList():Collections.singletonList(storeFilter.trim());
        return filterAndSortGames(source,search,list,sortMode);
    }
    static List<JSONObject> filterAndSortGames(List<JSONObject> source,String search,Collection<String> selectedStores,int sortMode){
        String term=normalizeTitle(search==null?"":search);
        boolean hasStores=selectedStores!=null && !selectedStores.isEmpty();
        List<JSONObject> out=new ArrayList<>();
        for(JSONObject game:source){
            if(!term.isEmpty() && !normalizeTitle(title(game)).contains(term))continue;
            if(hasStores){
                List<String> gs=gameStores(game);
                boolean matched=false;
                for(String f:selectedStores){
                    for(String s:gs)if(s.equalsIgnoreCase(f)){matched=true;break;}
                    if(matched)break;
                }
                if(!matched)continue;
            }
            out.add(game);
        }
        if(sortMode==1)out.sort((a,b)->normalizeTitle(title(a)).compareTo(normalizeTitle(title(b))));
        else if(sortMode==2)out.sort((a,b)->normalizeTitle(title(b)).compareTo(normalizeTitle(title(a))));
        return out;
    }
    private Set<String> favorites(){
        return new HashSet<>(prefs.getStringSet("favorites",Collections.emptySet()));
    }
    private boolean isFavorite(long gameId){
        return gameId>0 && favorites().contains(Long.toString(gameId));
    }
    private boolean toggleFavorite(long gameId){
        if(gameId<=0)return false;
        Set<String> set=favorites();
        String key=Long.toString(gameId);
        boolean added=set.add(key);
        if(!added)set.remove(key);
        prefs.edit().putStringSet("favorites",set).apply();
        return added;
    }
    static List<JSONObject> filterFavorites(List<JSONObject> games,Set<String> favIds){
        if(favIds==null || favIds.isEmpty())return new ArrayList<>();
        List<JSONObject> out=new ArrayList<>();
        for(JSONObject g:games)if(favIds.contains(Long.toString(id(g))))out.add(g);
        return out;
    }
    private void show(List<JSONObject> source,boolean focusList){
        List<String> stores=collectStores(source);
        if(!storeFilters.isEmpty() && !stores.isEmpty()){
            storeFilters.removeIf(f->{
                for(String s:stores)if(s.equalsIgnoreCase(f))return false;
                return true;
            });
        }
        if(sortChip!=null){
            sortChip.setText("Sırala: "+SORT_MODES[sortMode]+" ▾");
            styleChip(sortChip,sortMode!=0);
        }
        if(filterChip!=null){
            filterChip.setText("Mağaza: "+storeFilterLabel(storeFilters)+" ▾");
            styleChip(filterChip,!storeFilters.isEmpty());
        }
        if(favChip!=null){
            favChip.setText("★ Favoriler");
            styleChip(favChip,favOnly);
        }
        List<JSONObject> games=filterAndSortGames(source,search,storeFilters,sortMode);
        if(favOnly)games=filterFavorites(games,favorites());
        String term=normalizeTitle(search);
        boolean filtered=!term.isEmpty() || !storeFilters.isEmpty() || favOnly;
        status.setText(partialLibraries.contains(tab)?"Kütüphane eşitleniyor…  •  "+games.size()+" oyun":
            games.isEmpty() && filtered?"Oyun bulunamadı":
            (tab==2?"Install & Play":TABS[tab])+"   /   "+games.size()+(storeFilters.isEmpty() && !favOnly?"":" / "+source.size())+" oyun");
        list.setAdapter(new ArrayAdapter<JSONObject>(this,android.R.layout.simple_list_item_1,games){
            public View getView(int pos,View old,ViewGroup parent){
                JSONObject game=getItem(pos);
                GameCard card=old instanceof GameCard?(GameCard)old:new GameCard();
                card.bindGame(game,uiFocus==list && pos==listRow);
                return card;
            }
        });
        if(!games.isEmpty()){
            listRow=Math.min(positions[tab],games.size()-1);
            if(focusList || uiFocus==list)setUiFocus(list);
            else list.setSelection(listRow);
        }
    }
    private final Covers covers=new Covers();
    private final class GameCard extends LinearLayout {
        final ImageView art=new ImageView(MainActivity.this);
        final TextView titleView=text("",15,INK),storeView=badge("Boosteroid",0xff182435,SOFT),badgeView=text("",17,MINT),favView=text("★",15,MINT),chev=text("›",24,MUTED);
        GameCard(){
            super(MainActivity.this);
            boolean compact=prefs.getBoolean("compact_list",false);
            boolean showStore=prefs.getBoolean("show_store_badge",true);
            setGravity(Gravity.CENTER_VERTICAL);
            setPadding(dp(compact?6:9),dp(compact?5:8),dp(compact?10:12),dp(compact?5:8));
            FrameLayout tile=new FrameLayout(MainActivity.this);
            tile.setBackground(box(MINT_BG,0xff1f5950,10));tile.setClipToOutline(true);
            badgeView.setGravity(Gravity.CENTER);
            badgeView.setTypeface(Typeface.DEFAULT_BOLD);
            tile.addView(badgeView,-1,-1);
            art.setScaleType(ImageView.ScaleType.CENTER_CROP);
            tile.addView(art,-1,-1);
            addView(tile,dp(compact?(tv?68:56):(tv?90:78)),dp(compact?(tv?48:42):(tv?64:58)));
            LinearLayout labels=new LinearLayout(MainActivity.this);
            labels.setOrientation(VERTICAL);labels.setPadding(dp(compact?9:11),0,dp(6),0);
            titleView.setTextSize(compact?14:15);
            titleView.setTypeface(Typeface.DEFAULT_BOLD);
            titleView.setSingleLine();titleView.setEllipsize(android.text.TextUtils.TruncateAt.END);
            titleView.setPadding(0,0,0,dp(compact?2:4));
            labels.addView(titleView,-1,-2);
            storeView.setVisibility(showStore?View.VISIBLE:View.GONE);
            labels.addView(storeView,new LinearLayout.LayoutParams(-2,-2));
            addView(labels,new LinearLayout.LayoutParams(0,-2,1));
            favView.setPadding(dp(2),0,dp(2),0);
            addView(favView);
            chev.setTypeface(Typeface.DEFAULT_BOLD);
            chev.setPadding(dp(4),0,0,0);
            addView(chev);
        }
        private boolean highlighted;
        void highlight(boolean focused){
            if(getBackground()!=null && highlighted==focused)return;
            highlighted=focused;
            setBackground(focused?rowHighlight():box(CARD,BORDER,12));
            storeView.setTextColor(focused?MINT:SOFT);
            storeView.setBackground(box(focused?MINT_BG:0xff182435,focused?0xff1f5950:BORDER,6));
            chev.setTextColor(focused?MINT:MUTED);
        }
        void bindGame(JSONObject game,boolean focused){
            highlight(focused);
            String name=title(game);
            titleView.setText(name);
            String initials="";
            for(String part:name.trim().split("\\s+")){
                if(!part.isEmpty() && initials.length()<2)initials+=part.substring(0,part.offsetByCodePoints(0,1));
            }
            badgeView.setText(initials.toUpperCase(Locale.ROOT));
            String store=gameStore(game);
            storeView.setText(store.isEmpty()?"Boosteroid":store);
            boolean showFav=prefs.getBoolean("show_fav_icon",true);
            favView.setVisibility(showFav && isFavorite(id(game))?View.VISIBLE:View.GONE);
            covers.bind(art,Covers.find(game));
        }
    }
    private FrameLayout profileAvatarView(Cloud.Profile p,int sizeDp){
        FrameLayout av=new FrameLayout(this);
        GradientDrawable bg=new GradientDrawable();
        bg.setShape(GradientDrawable.OVAL);
        bg.setColor(MINT_BG);
        bg.setStroke(dp(1),0xff1f5950);
        av.setBackground(bg);
        av.setOutlineProvider(new android.view.ViewOutlineProvider(){
            @Override public void getOutline(View v,android.graphics.Outline o){
                o.setOval(0,0,v.getWidth(),v.getHeight());
            }
        });
        av.setClipToOutline(true);
        String who=p!=null && !p.displayName.isEmpty()?p.displayName:
            (p!=null && !p.email.isEmpty()?p.email:"BH");
        String initials="";
        for(String part:who.trim().split("\\s+")){
            if(!part.isEmpty() && initials.length()<2)
                initials+=part.substring(0,part.offsetByCodePoints(0,1));
        }
        if(initials.isEmpty())initials="BH";
        TextView initView=text(initials.toUpperCase(Locale.ROOT),sizeDp>=48?17:15,MINT);
        initView.setTypeface(Typeface.DEFAULT_BOLD);
        initView.setGravity(Gravity.CENTER);
        av.addView(initView,-1,-1);
        if(p!=null && p.avatarUrl!=null && !p.avatarUrl.isEmpty()){
            ImageView img=new ImageView(this);
            img.setScaleType(ImageView.ScaleType.CENTER_CROP);
            av.addView(img,-1,-1);
            covers.bind(img,p.avatarUrl);
        }
        return av;
    }
    private void detail(JSONObject selected){
        int g=reset("detail");
        String coverUrl=Covers.find(selected);
        FrameLayout heroWrap=new FrameLayout(this);
        heroWrap.setBackground(cardBox());
        heroWrap.setClipToOutline(true);
        LinearLayout hero=new LinearLayout(this);
        hero.setOrientation(LinearLayout.HORIZONTAL);
        hero.setGravity(Gravity.CENTER_VERTICAL);
        hero.setPadding(dp(14),dp(14),dp(14),dp(14));
        if(!coverUrl.isEmpty()){
            ImageView backdrop=new ImageView(this);
            backdrop.setScaleType(ImageView.ScaleType.CENTER_CROP);
            backdrop.setAlpha(0.24f);
            heroWrap.addView(backdrop,new FrameLayout.LayoutParams(-1,0));
            covers.bind(backdrop,coverUrl);
            View scrim=new View(this);
            scrim.setBackground(new GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{0x660b111a,0xee101824}));
            heroWrap.addView(scrim,new FrameLayout.LayoutParams(-1,0));
            hero.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or2,ob)->{
                int h=b-t;
                if(h>0 && backdrop.getLayoutParams().height!=h){
                    backdrop.getLayoutParams().height=h;
                    scrim.getLayoutParams().height=h;
                    backdrop.post(()->{backdrop.requestLayout();scrim.requestLayout();});
                }
            });
        }
        FrameLayout tile=new FrameLayout(this);
        tile.setBackground(box(MINT_BG,0xff1f5950,12));tile.setClipToOutline(true);
        TextView initialsView=text("",26,MINT);
        initialsView.setTypeface(Typeface.DEFAULT_BOLD);initialsView.setGravity(Gravity.CENTER);
        String name=title(selected);
        String init="";
        for(String part:name.trim().split("\\s+"))if(!part.isEmpty() && init.length()<2)init+=part.substring(0,part.offsetByCodePoints(0,1));
        initialsView.setText(init.toUpperCase(Locale.ROOT));
        tile.addView(initialsView,-1,-1);
        ImageView heroArt=new ImageView(this);
        heroArt.setScaleType(ImageView.ScaleType.CENTER_CROP);
        tile.addView(heroArt,-1,-1);
        covers.bind(heroArt,coverUrl);
        hero.addView(tile,dp(tv?132:96),dp(tv?96:72));
        LinearLayout meta=new LinearLayout(this);
        meta.setOrientation(LinearLayout.VERTICAL);
        meta.setPadding(dp(14),0,0,0);
        meta.addView(eyebrow(TABS[tab].toUpperCase(Locale.ROOT)+"  /  OYUN"));
        TextView hTitle=text(name,tv?20:17,INK);
        hTitle.setTypeface(Typeface.DEFAULT_BOLD);
        hTitle.setPadding(0,dp(4),0,dp(5));
        meta.addView(hTitle);
        String store=gameStore(selected);
        meta.addView(badge(store.isEmpty()?"Boosteroid":store,MINT_BG,MINT),new LinearLayout.LayoutParams(-2,-2));
        status.setTextSize(12);status.setTextColor(SOFT);status.setPadding(0,dp(6),0,0);
        meta.addView(status);
        hero.addView(meta,new LinearLayout.LayoutParams(0,-2,1));
        heroWrap.addView(hero,new FrameLayout.LayoutParams(-1,-2));
        LinearLayout.LayoutParams heroP=new LinearLayout.LayoutParams(-1,-2);
        heroP.bottomMargin=dp(10);
        page.addView(heroWrap,heroP);

        LinearLayout bar=row();
        long gid=id(selected);
        boolean same=activeGame!=null && activeGame.game==gid;
        Button play=primaryButton(same?"Oyuna devam et":"Yayını başlat",()->startGame(gid,same?activeGame.session:null));
        final Button[] favRef=new Button[1];
        favRef[0]=chipButton(isFavorite(gid)?"★ Favorilerde":"☆ Favori",isFavorite(gid),()->{
            boolean on=toggleFavorite(gid);
            favRef[0].setText(on?"★ Favorilerde":"☆ Favori");
            styleChip(favRef[0],on);
        });
        cell(bar,play);cell(bar,favRef[0]);cell(bar,button("← Geri",()->library(true)));
        LinearLayout.LayoutParams barP=new LinearLayout.LayoutParams(-1,-2);
        barP.bottomMargin=dp(8);
        page.addView(bar,barP);
        play.requestFocus();
        if(activeGame!=null && !same){
            TextView warn=text("Başlatıldığında açık oyun oturumu sonlandırılacak.",12,WARN);
            warn.setBackground(box(0xff2c2313,WARN,10));
            warn.setPadding(dp(12),dp(8),dp(12),dp(8));
            LinearLayout.LayoutParams wp=new LinearLayout.LayoutParams(-1,-2);
            wp.bottomMargin=dp(8);
            page.addView(warn,wp);
        }
        ScrollView sc=new ScrollView(this);sc.setFocusable(true);
        LinearLayout aboutCard=new LinearLayout(this);
        aboutCard.setOrientation(LinearLayout.VERTICAL);
        aboutCard.setBackground(cardBox());
        aboutCard.setPadding(dp(14),dp(12),dp(14),dp(14));
        TextView aboutHead=text("Oyun hakkında",14,INK);
        aboutHead.setTypeface(Typeface.DEFAULT_BOLD);
        aboutHead.setPadding(0,0,0,dp(6));
        aboutCard.addView(aboutHead);
        TextView info=text("Açıklama yükleniyor…",14,0xffd2deed);
        info.setLineSpacing(0,1.25f);
        info.setPadding(0,0,0,0);
        aboutCard.addView(info);
        sc.addView(aboutCard);
        page.addView(sc,new LinearLayout.LayoutParams(-1,0,1));
        task=network.submit(()->{
            try{
                JSONObject game=game(cloud.get(APPS+"/"+id(selected)));
                later(g,()->{
                    if(coverUrl.isEmpty())covers.bind(heroArt,Covers.find(game));
                    String pub=field(game,"publisher","developer");
                    String genre=field(game,"genre","category");
                    if(pub.equalsIgnoreCase(store))pub="";
                    if(genre.equalsIgnoreCase(store))genre="";
                    status.setText(pub.isEmpty()?genre:genre.isEmpty()?pub:pub+"   •   "+genre);
                    String desc=field(game,"description","shortDescription","summary");
                    info.setText(desc.isEmpty()?"Bu oyun için açıklama bulunamadı.":android.text.Html.fromHtml(desc,0));
                });
            }catch(Exception e){errorAt(g,e);}
        });
    }
    private LinearLayout settingCard(String title){
        LinearLayout card=new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(cardBox());
        card.setPadding(dp(14),dp(12),dp(14),dp(12));
        if(title!=null && !title.isEmpty()){
            TextView lbl=text(title,13,INK);
            lbl.setTypeface(Typeface.DEFAULT_BOLD);
            lbl.setPadding(0,0,0,dp(8));
            card.addView(lbl);
        }
        return card;
    }
    private LinearLayout.LayoutParams cardMargin(){
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
        lp.bottomMargin=dp(8);
        return lp;
    }
    static int clampIndex(int value,int length,int fallback){
        return (value>=0 && value<length)?value:fallback;
    }
    static String buildDiagnosticReport(String versionName,int versionCode,String device,String androidVersion,
            int sdkInt,boolean isTv,int screenW,int screenH,String resolution,int fps,int bitrate,
            String codec,String decoder,String scaling,String lastError,String userNote){
        StringBuilder sb=new StringBuilder();
        sb.append("### Crownsoid Android Tanı Bilgileri\n");
        sb.append("- Sürüm: ").append(versionName).append(" (build ").append(versionCode).append(")\n");
        sb.append("- Cihaz: ").append(device).append("\n");
        sb.append("- Sistem: Android ").append(androidVersion).append(" (API ").append(sdkInt).append(")\n");
        sb.append("- Mod: ").append(isTv?"Android TV":"Telefon / Tablet").append(" (").append(screenW).append("x").append(screenH).append(")\n");
        sb.append("- Yayın: ").append(resolution).append(" @ ").append(fps).append(" FPS, ").append(bitrate).append(" Mbps\n");
        sb.append("- Video: Codec=").append(codec).append(", Çözücü=").append(decoder).append(", Ölçekleme=").append(scaling).append("\n");
        if(lastError!=null && !lastError.trim().isEmpty())
            sb.append("- Son hata: ").append(lastError.trim()).append("\n");
        if(userNote!=null && !userNote.trim().isEmpty())
            sb.append("\n### Açıklama\n").append(userNote.trim()).append("\n");
        return sb.toString();
    }
    static String buildIssueUrl(String repoUrl,String title,String body){
        try{
            String encTitle=java.net.URLEncoder.encode(title==null?"":title,"UTF-8").replace("+","%20");
            String encBody=java.net.URLEncoder.encode(body==null?"":body,"UTF-8").replace("+","%20");
            return repoUrl+"/issues/new?title="+encTitle+"&body="+encBody;
        }catch(java.io.UnsupportedEncodingException e){
            return repoUrl+"/issues/new";
        }
    }
    private Switch styledSwitch(boolean checked,CompoundButton.OnCheckedChangeListener listener){
        Switch toggle=new Switch(this);
        toggle.setBackground(focusHighlight());
        toggle.setPadding(dp(8),dp(4),dp(8),dp(4));
        toggle.setChecked(checked);
        ColorStateList thumbTint=new ColorStateList(
            new int[][]{{android.R.attr.state_checked},{}},
            new int[]{MINT,0xffd0dceb});
        ColorStateList trackTint=new ColorStateList(
            new int[][]{{android.R.attr.state_checked},{}},
            new int[]{0x881f5950,BORDER});
        toggle.setThumbTintList(thumbTint);
        toggle.setTrackTintList(trackTint);
        toggle.setOnCheckedChangeListener(listener);
        return toggle;
    }
    private LinearLayout toggleCard(String title,String subtitle,boolean checked,CompoundButton.OnCheckedChangeListener listener){
        LinearLayout card=settingCard(null);
        LinearLayout r=row();
        LinearLayout textCol=new LinearLayout(this);
        textCol.setOrientation(LinearLayout.VERTICAL);
        TextView lbl=text(title,14,INK);
        lbl.setTypeface(Typeface.DEFAULT_BOLD);
        lbl.setPadding(dp(6),dp(2),dp(6),subtitle!=null && !subtitle.isEmpty()?0:dp(2));
        textCol.addView(lbl);
        if(subtitle!=null && !subtitle.isEmpty()){
            TextView sub=text(subtitle,12,MUTED);
            sub.setPadding(dp(6),dp(1),dp(6),dp(2));
            textCol.addView(sub);
        }
        r.addView(textCol,new LinearLayout.LayoutParams(0,-2,1));
        r.addView(styledSwitch(checked,listener));
        card.addView(r);
        return card;
    }
    private void openUrl(String url){
        try{
            Intent intent=new Intent(Intent.ACTION_VIEW,android.net.Uri.parse(url));
            intent.addCategory(Intent.CATEGORY_BROWSABLE);
            startActivity(intent);
        }catch(ActivityNotFoundException | SecurityException e){
            Toast.makeText(this,"Bağlantıyı açacak tarayıcı bulunamadı.",Toast.LENGTH_SHORT).show();
        }
    }
    private String appVersionName(){
        try{
            String v=getPackageManager().getPackageInfo(getPackageName(),0).versionName;
            return v!=null && !v.isEmpty()?v:"0.1.21-android.19";
        }catch(Exception e){return "0.1.21-android.19";}
    }
    private int appVersionCode(){
        try{
            android.content.pm.PackageInfo info=getPackageManager().getPackageInfo(getPackageName(),0);
            return (int)info.getLongVersionCode();
        }catch(Exception e){return 19;}
    }
    private String currentDiagnostics(String userNote){
        int resIdx=clampIndex(pref("res",1),HEIGHT.length,1);
        int fpsIdx=clampIndex(pref("fps",1),FPS.length,1);
        int codecIdx=clampIndex(pref("codec",0),CODECS.length,0);
        int decIdx=clampIndex(pref("decoder",0),DECODERS.length,0);
        int scaleIdx=clampIndex(pref("scale",0),SCALING_MODES.length,0);
        android.util.DisplayMetrics dm=getResources().getDisplayMetrics();
        String device=(Build.MANUFACTURER+" "+Build.MODEL).trim();
        String report=buildDiagnosticReport(appVersionName(),appVersionCode(),device,Build.VERSION.RELEASE,Build.VERSION.SDK_INT,
            tv,dm.widthPixels,dm.heightPixels,WIDTH[resIdx]+"×"+HEIGHT[resIdx],FPS[fpsIdx],pref("rate",20),
            CODECS[codecIdx],DECODERS[decIdx],SCALING_MODES[scaleIdx],lastError,userNote);
        if(speedReport!=null && speedReport.best!=null){
            SpeedTest.Result b=speedReport.best;
            report+="\n- Sunucu MS: "+b.label+" ("+b.avgMs+" ms, ±"+b.jitterMs+" ms, "+speedReport.quality+")\n";
        }
        return report;
    }
    private void settings(){
        settings(false);
    }
    private void settings(boolean openUpdates){
        if(!"settings".equals(screen))remember();
        reset("settings");
        if(openUpdates)settingsTab=SettingsTab.ABOUT;

        LinearLayout header=row();
        header.setBackground(box(SIDEBAR,BORDER,12));
        header.setPadding(dp(6),dp(5),dp(6),dp(5));
        Button backBtn=button("← Kütüphane",()->library(false));
        header.addView(backBtn,new LinearLayout.LayoutParams(-2,-2));
        TextView headTitle=text("Ayarlar",tv?18:16,INK);
        headTitle.setTypeface(Typeface.DEFAULT_BOLD);
        headTitle.setGravity(Gravity.CENTER);
        header.addView(headTitle,new LinearLayout.LayoutParams(0,-2,1));
        header.addView(dangerButton("Çıkış yap",this::signOut),new LinearLayout.LayoutParams(-2,-2));
        LinearLayout.LayoutParams hp=new LinearLayout.LayoutParams(-1,-2);
        hp.bottomMargin=dp(6);
        page.addView(header,hp);

        if(cloud.signedIn()){
            LinearLayout profBar=row();
            profBar.setBackground(box(CARD,BORDER,14));
            profBar.setPadding(dp(12),dp(10),dp(12),dp(10));
            profBar.setClickable(true);
            profBar.setFocusable(true);
            profBar.setOnClickListener(v->{settingsTab=SettingsTab.ABOUT;settings();});
            Cloud.Profile p=accountProfile;
            int avPx=dp(tv?48:44);
            LinearLayout.LayoutParams avP=new LinearLayout.LayoutParams(avPx,avPx);
            avP.rightMargin=dp(12);
            profBar.addView(profileAvatarView(p,tv?48:44),avP);

            LinearLayout infoCol=new LinearLayout(this);
            infoCol.setOrientation(LinearLayout.VERTICAL);
            String who=p!=null && !p.displayName.isEmpty()?p.displayName:
                (p!=null && !p.email.isEmpty()?p.email:"Boosteroid hesabı");
            TextView whoView=text(who,15,INK);
            whoView.setTypeface(Typeface.DEFAULT_BOLD);
            whoView.setSingleLine(true);
            infoCol.addView(whoView);
            if(p!=null && !p.email.isEmpty() && !p.email.equals(who)){
                TextView mailView=text(p.email,12,MUTED);
                mailView.setSingleLine(true);
                infoCol.addView(mailView);
            }
            String subTxt;int subBg,subFg;
            if(profileLoading || (p==null || !p.loaded)){
                subTxt="Profil yükleniyor…";subBg=SIDEBAR;subFg=SOFT;
            }else if(Boolean.TRUE.equals(p.subscriptionActive)){
                String st=p.subscriptionStatus.isEmpty()?"Aktif":p.subscriptionStatus;
                subTxt="● "+(p.subscriptionPlan.isEmpty()?st:st+" • "+p.subscriptionPlan);
                subBg=MINT_BG;subFg=MINT;
            }else if(Boolean.FALSE.equals(p.subscriptionActive)){
                subTxt=p.subscriptionStatus.isEmpty()?"Abonelik Yok":p.subscriptionStatus;
                subBg=DANGER_BG;subFg=WARN;
            }else{
                subTxt="Abonelik bilgisi yok";subBg=SIDEBAR;subFg=MUTED;
            }
            LinearLayout.LayoutParams subP=new LinearLayout.LayoutParams(-2,-2);
            subP.topMargin=dp(4);
            infoCol.addView(badge(subTxt,subBg,subFg),subP);
            profBar.addView(infoCol,new LinearLayout.LayoutParams(0,-2,1));

            TextView chev=text("›",20,MUTED);
            chev.setPadding(dp(8),0,dp(2),0);
            profBar.addView(chev,new LinearLayout.LayoutParams(-2,-2));

            LinearLayout.LayoutParams pbp=new LinearLayout.LayoutParams(-1,-2);
            pbp.bottomMargin=dp(8);
            page.addView(profBar,pbp);
        }

        LinearLayout tabBar=row();
        tabBar.setBackground(box(SIDEBAR,BORDER,12));
        tabBar.setPadding(dp(4),dp(4),dp(4),dp(4));
        Button activeTabBtn=null;
        for(SettingsTab section:SettingsTab.values()){
            boolean active=settingsTab==section;
            Button b=chipButton(section.label,active,()->{
                if(settingsTab!=section){settingsTab=section;settings();}
            });
            b.setSingleLine();
            b.setPadding(dp(6),dp(4),dp(6),dp(4));
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-2,-2,1);
            lp.setMargins(dp(2),dp(2),dp(2),dp(2));
            tabBar.addView(b,lp);
            if(active)activeTabBtn=b;
        }
        HorizontalScrollView tabs=new HorizontalScrollView(this);
        tabs.setFillViewport(true);
        tabs.setHorizontalScrollBarEnabled(false);
        tabs.addView(tabBar);
        LinearLayout.LayoutParams tp=new LinearLayout.LayoutParams(-1,-2);
        tp.bottomMargin=dp(8);
        page.addView(tabs,tp);

        ScrollView scroll=new ScrollView(this);
        page.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout panel=new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(panel);

        switch(settingsTab){
            case CONTROL:buildControlSettings(panel);break;
            case INTERFACE:buildInterfaceSettings(panel);break;
            case DIAGNOSTICS:buildDiagnosticsSettings(panel);break;
            case ABOUT:buildAboutSettings(panel,scroll,openUpdates);break;
            case STREAM:buildStreamSettings(panel);break;
        }
        Button active=activeTabBtn;
        if(active!=null){
            active.requestFocus();
            tabs.post(()->tabs.scrollTo(Math.max(0,active.getRight()+dp(6)-tabs.getWidth()),0));
        }else backBtn.requestFocus();
    }
    private void buildStreamSettings(LinearLayout panel){
        // 1. Çözünürlük (seçim menüsüyle)
        LinearLayout resCard=settingCard(null);
        LinearLayout resRow=row();
        TextView resLbl=text("Çözünürlük",14,INK);
        resLbl.setTypeface(Typeface.DEFAULT_BOLD);
        resRow.addView(resLbl,new LinearLayout.LayoutParams(0,-2,1));
        int resIdx=clampIndex(pref("res",1),HEIGHT.length,1);
        final Button[] resRef=new Button[1];
        resRef[0]=button(WIDTH[resIdx]+" × "+HEIGHT[resIdx]+"  ▾",()->{
            String[] labels=new String[HEIGHT.length];
            for(int i=0;i<HEIGHT.length;i++)labels[i]=WIDTH[i]+" × "+HEIGHT[i];
            int cur=clampIndex(pref("res",1),HEIGHT.length,1);
            showPickerModal("Çözünürlük seç",labels,null,cur,picked->{
                set("res",picked);
                resRef[0].setText(WIDTH[picked]+" × "+HEIGHT[picked]+"  ▾");
            },resRef[0]);
        });
        resRow.addView(resRef[0],new LinearLayout.LayoutParams(-2,-2));
        resCard.addView(resRow);
        panel.addView(resCard,cardMargin());

        // 2. Kare hızı
        LinearLayout fpsCard=settingCard("Kare hızı");
        LinearLayout fpsRow=row();
        Button[] fpsChips=new Button[FPS.length];
        int currentFps=clampIndex(pref("fps",1),FPS.length,1);
        for(int i=0;i<FPS.length;i++){
            int idx=i;
            fpsChips[i]=chipButton(FPS[i]+" FPS",currentFps==i,()->{
                set("fps",idx);
                for(int j=0;j<fpsChips.length;j++)styleChip(fpsChips[j],j==idx);
            });
            cell(fpsRow,fpsChips[i]);
        }
        fpsCard.addView(fpsRow);
        panel.addView(fpsCard,cardMargin());

        // 3. Codec & Çözücü
        LinearLayout decCard=settingCard("Video akışı");
        LinearLayout decRow=row();
        int codecIdx=clampIndex(pref("codec",0),CODECS.length,0);
        Button codec=button("Codec: "+CODECS[codecIdx],()->{});
        codec.setOnClickListener(v->{
            int current=clampIndex(pref("codec",0),CODECS.length,0);
            codec.setText("Codec: "+CODECS[set("codec",(current+1)%CODECS.length)]);
        });
        cell(decRow,codec);
        int decoderIdx=clampIndex(pref("decoder",0),DECODERS.length,0);
        Button decoder=button("Çözücü: "+DECODERS[decoderIdx],()->{});
        decoder.setOnClickListener(v->{
            int current=clampIndex(pref("decoder",0),DECODERS.length,0);
            decoder.setText("Çözücü: "+DECODERS[set("decoder",(current+1)%DECODERS.length)]);
        });
        cell(decRow,decoder);
        decCard.addView(decRow);
        panel.addView(decCard,cardMargin());

        // 4. Görüntü ölçekleme
        LinearLayout scaleCard=settingCard("Görüntü ölçekleme");
        LinearLayout scaleRow=row();
        Button[] scaleChips=new Button[SCALING_MODES.length];
        int scaleIdx=clampIndex(pref("scale",0),SCALING_MODES.length,0);
        for(int i=0;i<SCALING_MODES.length;i++){
            int idx=i;
            scaleChips[i]=chipButton(SCALING_MODES[i],scaleIdx==i,()->{
                set("scale",idx);
                for(int j=0;j<scaleChips.length;j++)styleChip(scaleChips[j],j==idx);
            });
            cell(scaleRow,scaleChips[i]);
        }
        scaleCard.addView(scaleRow);
        panel.addView(scaleCard,cardMargin());

        // 5. Ses seviyesi (Hoparlör kazancı)
        LinearLayout audioCard=settingCard("Ses seviyesi (Hoparlör kazancı)");
        LinearLayout audioRow=row();
        Button[] audioChips=new Button[AUDIO_PCT.length];
        int audioIdx=clampIndex(pref("audio",1),AUDIO_PCT.length,1);
        for(int i=0;i<AUDIO_PCT.length;i++){
            int idx=i;
            audioChips[i]=chipButton(AUDIO_PCT[i]+"%",audioIdx==i,()->{
                set("audio",idx);
                for(int j=0;j<audioChips.length;j++)styleChip(audioChips[j],j==idx);
            });
            cell(audioRow,audioChips[i]);
        }
        audioCard.addView(audioRow);
        panel.addView(audioCard,cardMargin());

        // 6. Bitrate slider
        LinearLayout rateCard=settingCard(null);
        LinearLayout rateHead=row();
        TextView rateLbl=text("Bağlantı hızı (bitrate)",14,INK);
        rateLbl.setTypeface(Typeface.DEFAULT_BOLD);
        rateHead.addView(rateLbl,new LinearLayout.LayoutParams(0,-2,1));
        TextView rateVal=text(pref("rate",20)+" Mbps",15,MINT);
        rateVal.setTypeface(Typeface.DEFAULT_BOLD);
        rateHead.addView(rateVal);
        rateCard.addView(rateHead);
        SeekBar seek=new SeekBar(this);seek.setMin(1);seek.setMax(100);seek.setProgress(pref("rate",20));
        seek.setKeyProgressIncrement(1);seek.setFocusable(true);
        seek.setBackground(focusHighlight());
        seek.getProgressDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        seek.getThumb().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        seek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar s,int value,boolean user){rateVal.setText(set("rate",value)+" Mbps");}
            public void onStartTrackingTouch(SeekBar s){}
            public void onStopTrackingTouch(SeekBar s){}
        });
        LinearLayout.LayoutParams seekP=new LinearLayout.LayoutParams(-1,dp(36));
        seekP.topMargin=dp(6);
        rateCard.addView(seek,seekP);
        LinearLayout rateBounds=row();
        TextView lo=text("1 Mbps",11,MUTED),hi=text("100 Mbps",11,MUTED);
        rateBounds.addView(lo,new LinearLayout.LayoutParams(0,-2,1));
        rateBounds.addView(hi);
        rateCard.addView(rateBounds);
        panel.addView(rateCard,cardMargin());

        // 7. Boosteroid Özel Ayarları: HDR, Klavye Dili, ICE/TURN Röle
        panel.addView(toggleCard("Boosteroid HDR (10-bit)","Ultra paket ve H.265/AV1 donanım desteği gerekir.",
            prefs.getBoolean("hdr",false),
            (v,on)->prefs.edit().putBoolean("hdr",on).apply()),cardMargin());

        LinearLayout kbCard=settingCard("Uzak klavye ve dil düzeni");
        LinearLayout kbRow=row();
        Button[] kbChips=new Button[KB_LANG_NAMES.length];
        int kbIdx=clampIndex(pref("kb_lang",0),KB_LANG_NAMES.length,0);
        for(int i=0;i<KB_LANG_NAMES.length;i++){
            int idx=i;
            kbChips[i]=chipButton(KB_LANG_NAMES[i],kbIdx==i,()->{
                set("kb_lang",idx);
                for(int j=0;j<kbChips.length;j++)styleChip(kbChips[j],j==idx);
            });
            cell(kbRow,kbChips[i]);
        }
        kbCard.addView(kbRow);
        panel.addView(kbCard,cardMargin());

        LinearLayout iceCard=settingCard("Bağlantı / ICE modu");
        LinearLayout iceRow=row();
        Button[] iceChips=new Button[ICE_MODES.length];
        int iceIdx=prefs.getBoolean("force_relay",false)?1:0;
        for(int i=0;i<ICE_MODES.length;i++){
            int idx=i;
            iceChips[i]=chipButton(ICE_MODES[i],iceIdx==i,()->{
                prefs.edit().putBoolean("force_relay",idx==1).apply();
                for(int j=0;j<iceChips.length;j++)styleChip(iceChips[j],j==idx);
            });
            cell(iceRow,iceChips[i]);
        }
        iceCard.addView(iceRow);
        panel.addView(iceCard,cardMargin());

        // 8. Oturum & Bildirimler
        panel.addView(toggleCard("Ekranı açık tut",null,prefs.getBoolean("keep_screen_on",true),
            (v,on)->prefs.edit().putBoolean("keep_screen_on",on).apply()),cardMargin());
        if(supportsPip()){
            panel.addView(toggleCard("Otomatik Resim İçinde Resim",null,prefs.getBoolean("auto_pip",true),
                (v,on)->prefs.edit().putBoolean("auto_pip",on).apply()),cardMargin());
        }
        panel.addView(toggleCard("Oturum özeti göster","Oyun sonunda FPS, bitrate ve paket kaybı özetini gösterir.",
            prefs.getBoolean("show_session_report",true),
            (v,on)->prefs.edit().putBoolean("show_session_report",on).apply()),cardMargin());
        panel.addView(toggleCard("Sıra hazır uyarısı (sesli)","İlk görüntü açıldığında kısa onay sesi çalar.",
            prefs.getBoolean("queue_chime",true),
            (v,on)->prefs.edit().putBoolean("queue_chime",on).apply()),cardMargin());

        // 9. Boosteroid Sunucu MS / Hız Testi
        LinearLayout speedCard=settingCard("Boosteroid Sunucu MS / Hız Testi");
        LinearLayout speedHead=row();
        String speedSummary;
        int speedColor=SOFT;
        if(speedRunning){
            speedSummary="Boosteroid sunucuları ölçülüyor…";
            speedColor=MINT;
        }else if(speedReport!=null && speedReport.best!=null){
            SpeedTest.Result b=speedReport.best;
            speedSummary="En yakın: "+b.label+"  •  "+b.avgMs+" ms (±"+b.jitterMs+" ms)  •  "+speedReport.quality;
            speedColor=MINT;
        }else if(!speedStatus.isEmpty()){
            speedSummary=speedStatus;
            speedColor=WARN;
        }else{
            speedSummary="Desteklenen Boosteroid ağ geçitlerine gecikme (ms) ölçülür.";
        }
        TextView speedTxt=text(speedSummary,13,speedColor);
        speedTxt.setTypeface(speedReport!=null && speedReport.best!=null?Typeface.DEFAULT_BOLD:Typeface.DEFAULT);
        speedHead.addView(speedTxt,new LinearLayout.LayoutParams(0,-2,1));
        Button speedBtn=button(speedRunning?"Ölçülüyor…":"Testi başlat",this::runSpeedTest);
        speedBtn.setEnabled(!speedRunning);
        speedHead.addView(speedBtn,new LinearLayout.LayoutParams(-2,-2));
        speedCard.addView(speedHead);
        if(speedReport!=null && speedReport.best!=null){
            TextView rec=text("Önerilen: "+speedReport.recommended,12,MUTED);
            rec.setPadding(dp(2),dp(6),dp(2),dp(2));
            speedCard.addView(rec);
            for(int i=0;i<Math.min(4,speedReport.servers.size());i++){
                SpeedTest.Result r=speedReport.servers.get(i);
                TextView line=text((i+1)+". "+r.label+"  •  "+r.avgMs+" ms (min "+r.minMs+" ms, ±"+r.jitterMs+" ms)",12,i==0?MINT:SOFT);
                line.setPadding(dp(4),dp(2),dp(4),0);
                speedCard.addView(line);
            }
        }
        panel.addView(speedCard,cardMargin());

        TextView note=text("Tercihler bu cihazda saklanır ve sonraki yayında uygulanır.",12,MUTED);
        note.setPadding(dp(6),dp(2),dp(6),dp(6));
        panel.addView(note);
    }
    private void buildControlSettings(LinearLayout panel){
        panel.addView(toggleCard("Parmak faresi","Dokunarak fare imlecini kontrol et.",
            prefs.getBoolean("finger_mouse",true),
            (v,on)->prefs.edit().putBoolean("finger_mouse",on).apply()),cardMargin());

        LinearLayout sensCard=settingCard(null);
        LinearLayout sensHead=row();
        TextView sensLbl=text("Dokunmatik imleç hassasiyeti",14,INK);
        sensLbl.setTypeface(Typeface.DEFAULT_BOLD);
        sensHead.addView(sensLbl,new LinearLayout.LayoutParams(0,-2,1));
        int curSens=Math.max(50,Math.min(250,pref("touch_sens",100)));
        TextView sensVal=text(String.format(Locale.US,"%.2f×",curSens/100f),15,MINT);
        sensVal.setTypeface(Typeface.DEFAULT_BOLD);
        sensHead.addView(sensVal);
        sensCard.addView(sensHead);
        SeekBar sensSeek=new SeekBar(this);sensSeek.setMin(50);sensSeek.setMax(250);sensSeek.setProgress(curSens);
        sensSeek.setKeyProgressIncrement(10);sensSeek.setFocusable(true);
        sensSeek.setBackground(focusHighlight());
        sensSeek.getProgressDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        sensSeek.getThumb().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        sensSeek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar s,int value,boolean user){
                set("touch_sens",value);
                sensVal.setText(String.format(Locale.US,"%.2f×",value/100f));
            }
            public void onStartTrackingTouch(SeekBar s){}
            public void onStopTrackingTouch(SeekBar s){}
        });
        LinearLayout.LayoutParams sp=new LinearLayout.LayoutParams(-1,dp(36));
        sp.topMargin=dp(6);
        sensCard.addView(sensSeek,sp);
        panel.addView(sensCard,cardMargin());

        panel.addView(toggleCard("Oyun kolu açıkken dokunmatik fare","Kapalıyken kol dışındaki dokunmalar yanlışlıkla fareye geçmez.",
            prefs.getBoolean("finger_mouse_with_pad",true),
            (v,on)->prefs.edit().putBoolean("finger_mouse_with_pad",on).apply()),cardMargin());
        panel.addView(toggleCard("Doğrudan tıklama","Kapalıyken ekran dokunmatik yüzey (trackpad) gibi çalışır.",
            prefs.getBoolean("direct_click",true),
            (v,on)->prefs.edit().putBoolean("direct_click",on).apply()),cardMargin());
        panel.addView(toggleCard("Gamepad fare modu","Sol analog imleç, Sağ analog/D-pad scroll (L3+R3 veya Start+R3). A/R1/R2 sol tık, B/L1/L2 sağ tık.",
            prefs.getBoolean("gamepad_mouse",false),
            (v,on)->prefs.edit().putBoolean("gamepad_mouse",on).apply()),cardMargin());
        LinearLayout dzCard=settingCard("Analog ölü bölge (deadzone)");
        LinearLayout dzRow=row();
        Button[] dzChips=new Button[DEADZONE_NAMES.length];
        int dzIdx=clampIndex(pref("stick_deadzone",1),DEADZONE_NAMES.length,1);
        for(int i=0;i<DEADZONE_NAMES.length;i++){
            int idx=i;
            dzChips[i]=chipButton(DEADZONE_NAMES[i],dzIdx==i,()->{
                set("stick_deadzone",idx);
                for(int j=0;j<dzChips.length;j++)styleChip(dzChips[j],j==idx);
            });
            cell(dzRow,dzChips[i]);
        }
        dzCard.addView(dzRow);
        panel.addView(dzCard,cardMargin());
        panel.addView(toggleCard("Gamepad titreşimi (rumble)","Oyun içi titreşim komutlarını kontrolcü motoruna iletir.",
            prefs.getBoolean("controller_rumble",true),
            (v,on)->prefs.edit().putBoolean("controller_rumble",on).apply()),cardMargin());
        panel.addView(toggleCard("Dokunsal titreşim","Sanal tuşlarda ve uzun basmada hafif geri bildirim.",
            prefs.getBoolean("haptics",true),
            (v,on)->prefs.edit().putBoolean("haptics",on).apply()),cardMargin());

        if(!tv){
            LinearLayout modeCard=settingCard("Varsayılan dokunmatik kontrol modu");
            LinearLayout modeRow=row();
            Button[] modeChips=new Button[TOUCH_MODES.length];
            int modeIdx=clampIndex(pref("touch_mode",1),TOUCH_MODES.length,1);
            for(int i=0;i<TOUCH_MODES.length;i++){
                int idx=i;
                modeChips[i]=chipButton(TOUCH_MODES[i],modeIdx==i,()->{
                    set("touch_mode",idx);
                    for(int j=0;j<modeChips.length;j++)styleChip(modeChips[j],j==idx);
                });
                cell(modeRow,modeChips[i]);
            }
            modeCard.addView(modeRow);
            panel.addView(modeCard,cardMargin());

            LinearLayout scaleCard=settingCard("Ekran üstü kontrol boyutu");
            LinearLayout scaleRow=row();
            Button[] scChips=new Button[CONTROL_SCALES.length];
            int scIdx=clampIndex(pref("ctrl_scale",1),CONTROL_SCALES.length,1);
            String[] scNames={"Küçük %85","Normal %100","Büyük %115"};
            for(int i=0;i<CONTROL_SCALES.length;i++){
                int idx=i;
                scChips[i]=chipButton(scNames[i],scIdx==i,()->{
                    set("ctrl_scale",idx);
                    for(int j=0;j<scChips.length;j++)styleChip(scChips[j],j==idx);
                });
                cell(scaleRow,scChips[i]);
            }
            scaleCard.addView(scaleRow);
            panel.addView(scaleCard,cardMargin());

            LinearLayout alphaCard=settingCard("Dokunmatik kontrol opaklığı");
            LinearLayout alphaRow=row();
            Button[] alphaChips=new Button[TOUCH_ALPHAS.length];
            int alphaIdx=clampIndex(pref("touch_alpha",3),TOUCH_ALPHAS.length,3);
            for(int i=0;i<TOUCH_ALPHAS.length;i++){
                int idx=i;
                alphaChips[i]=chipButton(TOUCH_ALPHAS[i]+"%",alphaIdx==i,()->{
                    set("touch_alpha",idx);
                    for(int j=0;j<alphaChips.length;j++)styleChip(alphaChips[j],j==idx);
                });
                cell(alphaRow,alphaChips[i]);
            }
            alphaCard.addView(alphaRow);
            panel.addView(alphaCard,cardMargin());
        }
    }
    private void runSpeedTest(){
        if(speedRunning)return;
        speedRunning=true;
        speedStatus="";
        if("settings".equals(screen) && settingsTab==SettingsTab.STREAM)settings();
        speedExecutor.execute(()->{
            try{
                SpeedTest.Report report=SpeedTest.run(cloud);
                ui.post(()->{
                    if(isDestroyed())return;
                    speedRunning=false;
                    speedReport=report;
                    speedStatus=report.best==null?"Boosteroid sunucularına ulaşılamadı.":"";
                    if("settings".equals(screen) && settingsTab==SettingsTab.STREAM)settings();
                });
            }catch(Exception e){
                ui.post(()->{
                    if(isDestroyed())return;
                    speedRunning=false;
                    speedStatus="Hız testi başarısız oldu.";
                    if("settings".equals(screen) && settingsTab==SettingsTab.STREAM)settings();
                });
            }
        });
    }
    private void buildInterfaceSettings(LinearLayout panel){
        // 0. Başlangıç sekmesi
        LinearLayout launchCard=settingCard("Başlangıç sekmesi");
        LinearLayout launchRow=row();
        Button[] launchChips=new Button[3];
        int launchIdx=clampIndex(pref("launch_tab",0),3,0);
        for(int i=0;i<3;i++){
            int idx=i;
            launchChips[i]=chipButton(TABS[i],launchIdx==i,()->{
                set("launch_tab",idx);
                for(int j=0;j<launchChips.length;j++)styleChip(launchChips[j],j==idx);
            });
            cell(launchRow,launchChips[i]);
        }
        launchCard.addView(launchRow);
        panel.addView(launchCard,cardMargin());

        // 1. Performans göstergesi + stil + opaklık + sayaç
        panel.addView(toggleCard("Performans göstergesi",null,prefs.getBoolean("overlay",true),
            (v,on)->prefs.edit().putBoolean("overlay",on).apply()),cardMargin());

        LinearLayout styleCard=settingCard("Gösterge görünümü");
        LinearLayout styleRow=row();
        Button[] styleChips=new Button[HUD_STYLES.length];
        int styleIdx=clampIndex(pref("hud_style",0),HUD_STYLES.length,0);
        for(int i=0;i<HUD_STYLES.length;i++){
            int idx=i;
            styleChips[i]=chipButton(HUD_STYLES[i],styleIdx==i,()->{
                set("hud_style",idx);
                for(int j=0;j<styleChips.length;j++)styleChip(styleChips[j],j==idx);
            });
            cell(styleRow,styleChips[i]);
        }
        styleCard.addView(styleRow);
        panel.addView(styleCard,cardMargin());

        // 2. Gösterge konumu
        LinearLayout posCard=settingCard("Gösterge konumu");
        LinearLayout posRow=row();
        Button[] posChips=new Button[HUD_POSITIONS.length];
        int posIdx=clampIndex(pref("hud_pos",0),HUD_POSITIONS.length,0);
        for(int i=0;i<HUD_POSITIONS.length;i++){
            int idx=i;
            posChips[i]=chipButton(HUD_POSITIONS[i],posIdx==i,()->{
                set("hud_pos",idx);
                for(int j=0;j<posChips.length;j++)styleChip(posChips[j],j==idx);
            });
            cell(posRow,posChips[i]);
        }
        posCard.addView(posRow);
        panel.addView(posCard,cardMargin());

        // 3. Gösterge metin boyutu
        LinearLayout sizeCard=settingCard("Gösterge metin boyutu");
        LinearLayout sizeRow=row();
        Button[] sizeChips=new Button[HUD_SIZES.length];
        int sizeIdx=clampIndex(pref("hud_size",1),HUD_SIZES.length,1);
        for(int i=0;i<HUD_SIZES.length;i++){
            int idx=i;
            sizeChips[i]=chipButton(HUD_SIZES[i],sizeIdx==i,()->{
                set("hud_size",idx);
                for(int j=0;j<sizeChips.length;j++)styleChip(sizeChips[j],j==idx);
            });
            cell(sizeRow,sizeChips[i]);
        }
        sizeCard.addView(sizeRow);
        panel.addView(sizeCard,cardMargin());

        // 4. Gösterge arka plan opaklığı
        LinearLayout opCard=settingCard(null);
        LinearLayout opHead=row();
        TextView opLbl=text("Gösterge arka plan opaklığı",14,INK);
        opLbl.setTypeface(Typeface.DEFAULT_BOLD);
        opHead.addView(opLbl,new LinearLayout.LayoutParams(0,-2,1));
        int curOp=Math.max(35,Math.min(95,pref("hud_opacity",85)));
        TextView opVal=text(curOp+"%",15,MINT);
        opVal.setTypeface(Typeface.DEFAULT_BOLD);
        opHead.addView(opVal);
        opCard.addView(opHead);
        SeekBar opSeek=new SeekBar(this);opSeek.setMin(35);opSeek.setMax(95);opSeek.setProgress(curOp);
        opSeek.setKeyProgressIncrement(5);opSeek.setFocusable(true);
        opSeek.setBackground(focusHighlight());
        opSeek.getProgressDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        opSeek.getThumb().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        opSeek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar s,int value,boolean user){opVal.setText(set("hud_opacity",value)+"%");}
            public void onStartTrackingTouch(SeekBar s){}
            public void onStopTrackingTouch(SeekBar s){}
        });
        LinearLayout.LayoutParams opP=new LinearLayout.LayoutParams(-1,dp(36));
        opP.topMargin=dp(6);
        opCard.addView(opSeek,opP);
        panel.addView(opCard,cardMargin());

        panel.addView(toggleCard("Oturum süresi sayacı","Performans panelinde geçen süreyi (dk:sn) gösterir.",
            prefs.getBoolean("session_timer",true),
            (v,on)->prefs.edit().putBoolean("session_timer",on).apply()),cardMargin());

        // 5. Kütüphane kartları
        panel.addView(toggleCard("Favori simgesini göster","Favori oyun kartlarında ★ simgesi görünür.",
            prefs.getBoolean("show_fav_icon",true),
            (v,on)->prefs.edit().putBoolean("show_fav_icon",on).apply()),cardMargin());
        panel.addView(toggleCard("Mağaza rozetlerini göster","Kartlarda Steam/Epic gibi mağaza etiketlerini gösterir.",
            prefs.getBoolean("show_store_badge",true),
            (v,on)->prefs.edit().putBoolean("show_store_badge",on).apply()),cardMargin());
        panel.addView(toggleCard("Kompakt kütüphane listesi","Oyun kartlarını daha dar ve yoğun gösterir.",
            prefs.getBoolean("compact_list",false),
            (v,on)->prefs.edit().putBoolean("compact_list",on).apply()),cardMargin());

        // 6. Otomatik güncelleme denetimi
        panel.addView(toggleCard("Otomatik güncelleme denetimi","Açılışta GitHub üzerinden yeni sürüm kontrol edilir.",
            prefs.getBoolean("auto_update",true),
            (v,on)->prefs.edit().putBoolean("auto_update",on).apply()),cardMargin());

        // 7. Veri ve tercihler
        LinearLayout dataCard=settingCard("Veri ve tercihler");
        LinearLayout dataRow=row();
        cell(dataRow,button("Kapak önbelleğini temizle",()->{
            covers.clearCache();
            Toast.makeText(this,"Kapak önbelleği temizlendi.",Toast.LENGTH_SHORT).show();
        }));
        cell(dataRow,dangerButton("Ayarları sıfırla",()->showModal(
            "Ayarları sıfırla?",
            "Tüm yayın ve arayüz tercihleri varsayılan değerlere döndürülecek.",
            new String[]{"Vazgeç","Sıfırla"},
            new Runnable[]{
                ()->{},
                ()->{
                    prefs.edit().clear().apply();
                    settings();
                    Toast.makeText(this,"Ayarlar sıfırlandı.",Toast.LENGTH_SHORT).show();
                }
            })));
        dataCard.addView(dataRow);
        panel.addView(dataCard,cardMargin());
    }
    private void buildDiagnosticsSettings(LinearLayout panel){
        // 1. Pil optimizasyonu / arka plan izni
        android.os.PowerManager pm=(android.os.PowerManager)getSystemService(POWER_SERVICE);
        boolean ignoring=pm!=null && pm.isIgnoringBatteryOptimizations(getPackageName());
        LinearLayout batCard=settingCard("Pil optimizasyonu ve arka plan");
        LinearLayout batRow=row();
        TextView batMsg=text(ignoring
            ?"İzinli — arka planda sıra veya yayın bağlantısı kesilmez."
            :"Kısıtlı — Android arka planda bağlantıyı/sırayı durdurabilir.",
            12,ignoring?MINT:WARN);
        batRow.addView(batMsg,new LinearLayout.LayoutParams(0,-2,1));
        if(!ignoring){
            batRow.addView(primaryButton("İzin ver",()->{
                try{
                    startActivity(new Intent(android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));
                }catch(Exception e){
                    try{
                        startActivity(new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            android.net.Uri.parse("package:"+getPackageName())));
                    }catch(Exception ignored){}
                }
            }));
        }
        batCard.addView(batRow);
        panel.addView(batCard,cardMargin());

        // 2. Codec & Donanım Tanılama
        List<CodecDiagnostics.CodecInfo> codecs=CodecDiagnostics.probe();
        int hwCount=CodecDiagnostics.hardwareCount(codecs);
        LinearLayout codecCard=settingCard("Codec ve Donanım Tanılama");
        LinearLayout pills=row();
        LinearLayout.LayoutParams pGap=new LinearLayout.LayoutParams(-2,-2);
        pGap.rightMargin=dp(6);pGap.bottomMargin=dp(8);
        pills.addView(badge(hwCount+"/"+codecs.size()+" Donanım",hwCount>0?MINT_BG:0xff2c2313,hwCount>0?MINT:WARN),pGap);
        LinearLayout.LayoutParams pGap2=new LinearLayout.LayoutParams(-2,-2);
        pGap2.rightMargin=dp(6);pGap2.bottomMargin=dp(8);
        pills.addView(badge(tv?"Android TV":"Mobil/Tablet",0xff182435,SOFT),pGap2);
        LinearLayout.LayoutParams pGap3=new LinearLayout.LayoutParams(-2,-2);
        pGap3.bottomMargin=dp(8);
        pills.addView(badge("API "+Build.VERSION.SDK_INT,0xff182435,SOFT),pGap3);
        codecCard.addView(pills);
        for(CodecDiagnostics.CodecInfo ci:codecs){
            LinearLayout item=new LinearLayout(this);
            item.setOrientation(LinearLayout.VERTICAL);
            item.setBackground(box(SIDEBAR,BORDER,10));
            item.setPadding(dp(10),dp(8),dp(10),dp(8));
            LinearLayout top=row();
            TextView cname=text(ci.label,13,INK);cname.setTypeface(Typeface.DEFAULT_BOLD);
            cname.setPadding(0,0,0,0);
            top.addView(cname,new LinearLayout.LayoutParams(0,-2,1));
            int col=ci.hardware?MINT:(ci.available?WARN:MUTED);
            top.addView(badge(ci.statusText,ci.hardware?MINT_BG:(ci.available?0xff2c2313:0xff182435),col));
            item.addView(top);
            if(!ci.decoderName.isEmpty()){
                TextView dname=text(ci.decoderName,11,MUTED);
                dname.setPadding(0,dp(2),0,0);
                item.addView(dname);
            }
            LinearLayout.LayoutParams ip=new LinearLayout.LayoutParams(-1,-2);
            ip.bottomMargin=dp(6);
            codecCard.addView(item,ip);
        }
        String device=(Build.MANUFACTURER+" "+Build.MODEL).trim();
        codecCard.addView(button("Codec tanısını kopyala",()->{
            String report=CodecDiagnostics.formatReport(codecs,tv,Build.VERSION.SDK_INT,device);
            ClipboardManager cb=(ClipboardManager)getSystemService(CLIPBOARD_SERVICE);
            if(cb!=null){
                cb.setPrimaryClip(ClipData.newPlainText("Crownsoid Codec Diagnostics",report));
                Toast.makeText(this,"Codec tanılama raporu kopyalandı.",Toast.LENGTH_SHORT).show();
            }
        }));
        panel.addView(codecCard,cardMargin());

        // 3. Oturum günlükleri (temizlenmiş)
        LinearLayout logCard=settingCard("Oturum günlükleri ("+SessionLog.count()+" kayıt)");
        TextView logNote=text("Token, çerez ve oturum kimlikleri otomatik olarak maskelenir.",12,MUTED);
        logNote.setPadding(dp(2),0,dp(2),dp(8));
        logCard.addView(logNote);
        LinearLayout logRow=row();
        cell(logRow,button("Günlüğü kopyala",()->{
            ClipboardManager cb=(ClipboardManager)getSystemService(CLIPBOARD_SERVICE);
            if(cb!=null){
                cb.setPrimaryClip(ClipData.newPlainText("Crownsoid Logs",SessionLog.dump()));
                Toast.makeText(this,"Oturum günlüğü kopyalandı.",Toast.LENGTH_SHORT).show();
            }
        }));
        cell(logRow,button("Günlüğü kaydet",()->{
            try{
                java.io.File dir=getExternalFilesDir(null);
                if(dir==null)dir=getFilesDir();
                java.io.File out=new java.io.File(dir,"crownsoid-log.txt");
                try(java.io.FileOutputStream fos=new java.io.FileOutputStream(out)){
                    fos.write(SessionLog.dump().getBytes(java.nio.charset.StandardCharsets.UTF_8));
                }
                Toast.makeText(this,"Kaydedildi: "+out.getName(),Toast.LENGTH_LONG).show();
            }catch(Exception ex){
                Toast.makeText(this,"Günlük kaydedilemedi.",Toast.LENGTH_SHORT).show();
            }
        }));
        logCard.addView(logRow);
        panel.addView(logCard,cardMargin());

        // 4. Hata bildirimi (GitHub)
        buildBugReportSettings(panel);
    }
    private void buildBugReportSettings(LinearLayout panel){
        LinearLayout infoCard=settingCard("Hata bildirimi");
        TextView info=text("Bir hata ile karşılaştıysan aşağıdaki cihaz ve yayın bilgilerini GitHub üzerinden paylaşabilirsin. Hesap bilgilerin ve oturum anahtarların dahil edilmez.",13,SOFT);
        info.setLineSpacing(0,1.2f);
        info.setPadding(dp(2),0,dp(2),0);
        infoCard.addView(info);
        panel.addView(infoCard,cardMargin());

        LinearLayout noteCard=settingCard("Sorun açıklaması");
        EditText noteInput=new EditText(this);
        noteInput.setHint("Kısa sorun açıklaması (isteğe bağlı)");
        noteInput.setMinLines(2);
        noteInput.setMaxLines(3);
        noteInput.setGravity(Gravity.TOP|Gravity.LEFT);
        noteInput.setTextColor(INK);noteInput.setHintTextColor(MUTED);
        noteInput.setBackground(box(SIDEBAR,BORDER,10));
        noteInput.setPadding(dp(12),dp(9),dp(12),dp(9));
        noteInput.setSaveEnabled(false);
        noteCard.addView(noteInput,new LinearLayout.LayoutParams(-1,-2));
        panel.addView(noteCard,cardMargin());

        LinearLayout diagCard=settingCard("Tanı bilgileri önizlemesi");
        TextView diagView=text(currentDiagnostics(""),12,SOFT);
        diagView.setTypeface(Typeface.MONOSPACE);
        diagView.setBackground(box(SIDEBAR,BORDER,10));
        diagView.setPadding(dp(10),dp(8),dp(10),dp(8));
        diagView.setLineSpacing(dp(2),1.1f);
        diagView.setTextIsSelectable(true);
        diagCard.addView(diagView,new LinearLayout.LayoutParams(-1,-2));
        panel.addView(diagCard,cardMargin());

        LinearLayout actions=row();
        cell(actions,primaryButton("GitHub'da hata bildir",()->{
            String report=currentDiagnostics(noteInput.getText().toString());
            openUrl(buildIssueUrl(REPO_URL,"Android: Hata bildirimi",report));
        }));
        cell(actions,button("Tanı bilgilerini kopyala",()->{
            String report=currentDiagnostics(noteInput.getText().toString());
            ClipboardManager cb=(ClipboardManager)getSystemService(CLIPBOARD_SERVICE);
            if(cb!=null){
                cb.setPrimaryClip(ClipData.newPlainText("Crownsoid Diagnostics",report));
                Toast.makeText(this,"Tanı bilgileri panoya kopyalandı.",Toast.LENGTH_SHORT).show();
            }
        }));
        panel.addView(actions,cardMargin());
    }
    private void buildAboutSettings(LinearLayout panel,ScrollView scroll,boolean openUpdates){
        LinearLayout brandCard=settingCard(null);
        brandCard.addView(brandRow(28,22));
        LinearLayout eye=eyebrow("AÇIK KAYNAK İSTEMCİ");
        LinearLayout.LayoutParams ep=new LinearLayout.LayoutParams(-2,-2);
        ep.topMargin=dp(10);
        brandCard.addView(eye,ep);
        LinearLayout.LayoutParams vp=new LinearLayout.LayoutParams(-2,-2);
        vp.topMargin=dp(8);
        brandCard.addView(badge("v"+appVersionName()+"  (build "+appVersionCode()+")",MINT_BG,MINT),vp);
        TextView desc=text("Boosteroid bulut oyun hizmeti için açık kaynaklı yerel Android ve Android TV istemcisi.",13,SOFT);
        desc.setLineSpacing(0,1.2f);
        desc.setPadding(dp(2),dp(10),dp(2),0);
        brandCard.addView(desc);
        panel.addView(brandCard,cardMargin());

        // Hesap Profili & Abonelik
        if(cloud.signedIn()){
            LinearLayout profCard=settingCard("Hesap Profili & Abonelik");
            Cloud.Profile p=accountProfile;
            String badgeTxt;int badgeBg,badgeFg;
            if(profileLoading || p==null || !p.loaded){
                badgeTxt="Yükleniyor…";badgeBg=SIDEBAR;badgeFg=SOFT;
            }else if(Boolean.TRUE.equals(p.subscriptionActive)){
                badgeTxt=p.subscriptionStatus.isEmpty()?"Aktif":p.subscriptionStatus;
                badgeBg=MINT_BG;badgeFg=MINT;
            }else if(Boolean.FALSE.equals(p.subscriptionActive)){
                badgeTxt=p.subscriptionStatus.isEmpty()?"Abonelik Yok":p.subscriptionStatus;
                badgeBg=DANGER_BG;badgeFg=WARN;
            }else{
                badgeTxt="Bilinmiyor";badgeBg=SIDEBAR;badgeFg=MUTED;
            }
            LinearLayout bWrap=row();
            bWrap.setPadding(dp(2),0,dp(2),dp(8));
            int avSz=dp(44);
            LinearLayout.LayoutParams avLp=new LinearLayout.LayoutParams(avSz,avSz);
            avLp.rightMargin=dp(10);
            bWrap.addView(profileAvatarView(p,44),avLp);
            bWrap.addView(badge(badgeTxt,badgeBg,badgeFg),new LinearLayout.LayoutParams(-2,-2));
            profCard.addView(bWrap);
            String userVal=p!=null && !p.displayName.isEmpty()?p.displayName:"—";
            String mailVal=p!=null && !p.email.isEmpty()?p.email:"—";
            String statusVal=p!=null && !p.subscriptionStatus.isEmpty()?p.subscriptionStatus:badgeTxt;
            String planVal=p!=null && !p.subscriptionPlan.isEmpty()?p.subscriptionPlan:"—";
            String untilVal=p!=null && !p.subscriptionUntil.isEmpty()?p.subscriptionUntil:"—";
            String profInfo="• Kullanıcı: "+userVal+"\n"
                +"• E-posta: "+mailVal+"\n"
                +"• Abonelik: "+statusVal+"\n"
                +"• Plan: "+planVal+"\n"
                +"• Geçerlilik: "+untilVal;
            TextView profTxt=text(profInfo,13,SOFT);
            profTxt.setLineSpacing(dp(2),1.25f);
            profTxt.setPadding(dp(2),0,dp(2),dp(8));
            profCard.addView(profTxt);
            LinearLayout profActions=row();
            cell(profActions,button(profileLoading?"Yenileniyor…":"Profili yenile",()->{
                if(!profileLoading)fetchAccountProfile(true);
            }));
            profCard.addView(profActions);
            panel.addView(profCard,cardMargin());
        }

        // Güncelleme (GitHub)
        LinearLayout updCard=settingCard("Güncelleme (GitHub)");
        TextView updStatusView=text("",13,availableUpdate!=null?MINT:SOFT);
        updStatusView.setPadding(dp(2),0,dp(2),dp(6));
        updCard.addView(updStatusView);
        ProgressBar bar=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        bar.setMax(100);
        bar.getProgressDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        LinearLayout.LayoutParams bp=new LinearLayout.LayoutParams(-1,dp(8));
        bp.bottomMargin=dp(8);
        updCard.addView(bar,bp);
        LinearLayout updActions=row();
        Updater.ReleaseInfo rel=availableUpdate;
        Button installButton=rel==null?null:primaryButton("İndir ve kur",()->startApkUpdate(rel));
        if(installButton!=null){
            cell(updActions,installButton);
            cell(updActions,button("Sürüm sayfası",()->openUrl(rel.htmlUrl)));
        }
        Button check=button("Güncellemeleri denetle",()->checkForUpdates(false));
        updateAction=installButton!=null?installButton:check;
        cell(updActions,check);
        updCard.addView(updActions);
        // Keep the current scroll position and gamepad focus during downloads.
        refreshUpdateUi=()->{
            updStatusView.setText(updateDownloading?"İndiriliyor… %"+updateProgress:
                updateChecking?"GitHub üzerinden güncelleme denetleniyor…":
                !updateStatus.isEmpty()?updateStatus:"Mevcut sürüm: v"+appVersionName());
            bar.setVisibility(updateDownloading?View.VISIBLE:View.GONE);
            bar.setProgress(updateProgress);
            boolean idle=!updateChecking && !updateDownloading;
            check.setEnabled(idle);
            check.setText(updateChecking?"Denetleniyor…":"Güncellemeleri denetle");
            if(installButton!=null){
                installButton.setEnabled(idle);
                installButton.setText(updateDownloading?"İndiriliyor…":"İndir ve kur");
            }
        };
        refreshUpdateUi.run();
        if(availableUpdate!=null && availableUpdate.notes!=null && !availableUpdate.notes.isEmpty()){
            TextView chHeader=text("Bu güncellemede değişenler ("+availableUpdate.tag+"):",12,MINT);
            chHeader.setPadding(dp(2),dp(2),dp(2),dp(2));
            updCard.addView(chHeader);
            TextView chBody=text(availableUpdate.notes,12,SOFT);
            chBody.setLineSpacing(dp(2),1.2f);
            chBody.setPadding(dp(2),0,dp(2),dp(8));
            updCard.addView(chBody);
        }
        panel.addView(updCard,cardMargin());
        if(openUpdates){
            Button target=updateAction;
            scroll.post(()->{
                if(updateAction!=target)return;
                if(updCard.getHeight()<=scroll.getHeight())scroll.scrollTo(0,updCard.getTop());
                setUiFocus(target);
            });
        }

        LinearLayout linksCard=settingCard("Bağlantılar");
        LinearLayout linksRow=row();
        cell(linksRow,button("GitHub Deposu",()->openUrl(REPO_URL)));
        cell(linksRow,button("Sürümler (Releases)",()->openUrl(REPO_URL+"/releases")));
        cell(linksRow,button("Lisans (MIT)",()->openUrl(REPO_URL+"/blob/main/LICENSE")));
        linksCard.addView(linksRow);
        panel.addView(linksCard,cardMargin());

        LinearLayout compCard=settingCard("Bileşenler ve Cihaz");
        String device=(Build.MANUFACTURER+" "+Build.MODEL).trim();
        String details="• Bileşenler: WebRTC Android SDK, OkHttp, ZXing, Rust JNI Input\n"
            +"• Cihaz: "+device+"\n"
            +"• Sistem: Android "+Build.VERSION.RELEASE+" (API "+Build.VERSION.SDK_INT+")\n"
            +"• Arayüz modu: "+(tv?"Android TV":"Telefon / Tablet");
        TextView compText=text(details,13,SOFT);
        compText.setLineSpacing(dp(2),1.25f);
        compText.setPadding(dp(2),0,dp(2),0);
        compCard.addView(compText);
        panel.addView(compCard,cardMargin());

        LinearLayout logCard=settingCard("Sürüm Notları (Değişiklik Günlüğü)");
        String notes;
        if(!releaseChangelog.isEmpty()){
            StringBuilder sb=new StringBuilder();
            for(int i=0;i<releaseChangelog.size();i++){
                Updater.ReleaseNotes entry=releaseChangelog.get(i);
                if(i>0)sb.append("\n\n");
                sb.append(entry.tag).append('\n').append(entry.notes);
            }
            notes=sb.toString();
        }else{
            notes="v0.1.19\n"
                +"• Hesap profili ve abonelik durumu (Windows, macOS, Linux, Android, PS4)\n"
                +"• Linux ve macOS yerel WebRTC oyun yayını ve kapak görseli düzeltmesi\n\n"
                +"v0.1.18\n"
                +"• Gerçek Boosteroid mağaza algılama (desteklenmeyen mağazalar listelenmez)\n"
                +"• Tek ve çoklu seçim mağaza filtresi (Temizle / Uygula)\n\n"
                +"v0.1.17\n"
                +"• Canlı GitHub Değişiklik Günlüğü (yeni güncelleme kartında ve Hakkında ekranında)\n"
                +"• Depo genelinde CHANGELOG.md ve PS4 oturum sonlandırma / drift düzeltmeleri";
        }
        TextView notesView=text(notes,12,SOFT);
        notesView.setLineSpacing(dp(2),1.25f);
        notesView.setPadding(dp(2),0,dp(2),0);
        logCard.addView(notesView);
        panel.addView(logCard,cardMargin());
    }
    private void checkForUpdates(boolean silent){
        if(updateChecking || updateDownloading)return;
        updateChecking=true;
        if(refreshUpdateUi!=null)refreshUpdateUi.run();
        String ver=appVersionName();
        updateExecutor.execute(()->{
            try{
                Updater.CheckResult result=Updater.checkWithChangelog(ver);
                Updater.ReleaseInfo found=result.available;
                ui.post(()->{
                    if(isDestroyed())return;
                    updateChecking=false;
                    availableUpdate=found;
                    if(!result.changelog.isEmpty())releaseChangelog=result.changelog;
                    updateStatus=found!=null?"Yeni sürüm hazır: "+found.tag:"Güncel sürümdesiniz (v"+ver+")";
                    if("settings".equals(screen) && settingsTab==SettingsTab.ABOUT)settings(!silent);
                    else if(refreshUpdateUi!=null)refreshUpdateUi.run();
                });
            }catch(Exception e){
                ui.post(()->{
                    if(isDestroyed())return;
                    updateChecking=false;
                    if(!silent)updateStatus="Güncelleme denetlenemedi ("+e.getClass().getSimpleName()+")";
                    if(refreshUpdateUi!=null)refreshUpdateUi.run();
                });
            }
        });
    }
    private void startApkUpdate(Updater.ReleaseInfo info){
        if(updateChecking || updateDownloading || info==null)return;
        updateDownloading=true;updateProgress=0;
        if(refreshUpdateUi!=null)refreshUpdateUi.run();
        String ver=appVersionName();
        updateExecutor.execute(()->{
            try{
                java.io.File apk=Updater.download(getApplicationContext(),info,ver,pct->ui.post(()->{
                    if(isDestroyed() || pct==updateProgress)return;
                    updateProgress=pct;
                    if(refreshUpdateUi!=null)refreshUpdateUi.run();
                }));
                ui.post(()->{
                    if(isDestroyed())return;
                    updateDownloading=false;
                    updateProgress=100;
                    pendingUpdateFile=apk;
                    updateStatus="İndirme tamamlandı. Kurulum açılıyor…";
                    if(refreshUpdateUi!=null)refreshUpdateUi.run();
                    installDownloadedApk(apk,info);
                });
            }catch(Exception e){
                ui.post(()->{
                    if(isDestroyed())return;
                    updateDownloading=false;
                    updateStatus="İndirme başarısız: "+(e.getMessage()!=null?e.getMessage():e.getClass().getSimpleName());
                    if(refreshUpdateUi!=null)refreshUpdateUi.run();
                });
            }
        });
    }
    private void installDownloadedApk(java.io.File apk,Updater.ReleaseInfo info){
        if(apk==null || !apk.isFile())return;
        if(!getPackageManager().canRequestPackageInstalls()){
            Toast.makeText(this,"APK kurulumu için bilinmeyen kaynak izni ver.",Toast.LENGTH_LONG).show();
            try{
                startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    android.net.Uri.parse("package:"+getPackageName())));
            }catch(ActivityNotFoundException | SecurityException e){
                openUrl(info.htmlUrl);
            }
            return;
        }
        try{
            Intent install=new Intent(Intent.ACTION_INSTALL_PACKAGE);
            install.setDataAndType(ApkFileProvider.updateUri(this),"application/vnd.android.package-archive");
            install.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
            try{
                startActivity(install);
            }catch(ActivityNotFoundException | SecurityException unsupported){
                startActivity(install.setAction(Intent.ACTION_VIEW));
            }
            pendingUpdateFile=null;
        }catch(ActivityNotFoundException | SecurityException e){
            Toast.makeText(this,"Kurulum açılamadı, tarayıcıdan indir.",Toast.LENGTH_SHORT).show();
            openUrl(info.htmlUrl);
        }
    }

    private ScrollView loading;
    private LinearLayout loadingCard;
    private void startGame(long id,String resumeSession){
        int g=reset("queue");
        root.removeView(page);
        loading=new ScrollView(this);
        loading.setFillViewport(true);
        loading.setBackgroundColor(BG);
        loading.addView(page,-1,-2);
        root.addView(loading,-1,-1);
        controls=new TouchControls(this,getSystemService(InputManager.class),this::streamMenu,this::openSystemKeyboard,!tv,supportsPip()?this::openPip:null);
        controls.setHudToggle(()->cycleHud(true));
        if(!tv){
            controls.setInitialMode(TOUCH_MODE_VALUES[clampIndex(pref("touch_mode",1),TOUCH_MODE_VALUES.length,1)]);
            controls.setAlpha(TOUCH_ALPHAS[clampIndex(pref("touch_alpha",3),TOUCH_ALPHAS.length,3)]/100f);
        }
        root.addView(controls,-1,-1);
        page.setGravity(Gravity.CENTER);
        page.setBackgroundColor(BG);
        LinearLayout card=new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setGravity(Gravity.CENTER_HORIZONTAL);
        card.setBackground(cardBox());
        card.setPadding(dp(22),dp(22),dp(22),dp(20));
        loadingCard=card;
        card.addView(brandRow(26,20),new LinearLayout.LayoutParams(-2,-2));
        LinearLayout eye=eyebrow("BOOSTEROID");
        LinearLayout.LayoutParams ep=new LinearLayout.LayoutParams(-2,-2);
        ep.topMargin=dp(12);
        card.addView(eye,ep);
        ProgressBar spin=new ProgressBar(this);
        spin.getIndeterminateDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
        LinearLayout.LayoutParams sp=new LinearLayout.LayoutParams(dp(44),dp(44));
        sp.topMargin=dp(14);sp.bottomMargin=dp(10);
        card.addView(spin,sp);
        status.setGravity(Gravity.CENTER);status.setTextSize(14);status.setTextColor(INK);
        card.addView(status,new LinearLayout.LayoutParams(-1,-2));
        Button cancel=button("İptal",()->stopGame(""));
        LinearLayout.LayoutParams cp=new LinearLayout.LayoutParams(-1,-2);
        cp.topMargin=dp(14);
        card.addView(cancel,cp);cancel.requestFocus();
        int maxW=Math.min(dp(380),getResources().getDisplayMetrics().widthPixels-dp(32));
        page.addView(card,new LinearLayout.LayoutParams(maxW,-2));
        if(prefs.getBoolean("keep_screen_on",true))
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        Launch request=new Launch(cloud,id);request.resumeSession=resumeSession;launch=request;
        task=network.submit(()->{
            try{
                request.open(msg->later(g,()->status.setText(msg)));
                later(g,()->play(g,request));
            }catch(LoginRequired expired){later(g,this::authError);}
            catch(Exception e){later(g,()->stopGame(error(e)));}
        });
    }
    private boolean supportsPip(){
        return !tv && getPackageManager().hasSystemFeature(android.content.pm.PackageManager.FEATURE_PICTURE_IN_PICTURE);
    }
    private void openPip(){
        if(!supportsPip() || !"stream".equals(screen) || isInPictureInPictureMode() || input==null)return;
        closeSystemKeyboard();
        closeModal();
        controls.release();
        if(video.hasPointerCapture())video.releasePointerCapture();
        android.util.Rational aspect=new android.util.Rational(Math.max(1,streamW),Math.max(1,streamH));
        if(aspect.floatValue()<0.43f || aspect.floatValue()>2.38f)aspect=new android.util.Rational(16,9);
        PictureInPictureParams.Builder params=new PictureInPictureParams.Builder().setAspectRatio(aspect);
        Rect source=new Rect();
        if(video.getGlobalVisibleRect(source))params.setSourceRectHint(source);
        try{
            if(enterPictureInPictureMode(params.build()))return;
        }catch(IllegalStateException | IllegalArgumentException | SecurityException ignored){}
        Toast.makeText(this,"Resim içinde resim iznini kontrol et.",Toast.LENGTH_SHORT).show();
    }
    @Override protected void onUserLeaveHint(){
        super.onUserLeaveHint();
        if("stream".equals(screen) && modal==null && prefs.getBoolean("auto_pip",true))openPip();
    }
    @Override public void onPictureInPictureModeChanged(boolean small,Configuration config){
        super.onPictureInPictureModeChanged(small,config);
        if(controls!=null)controls.setVisibility(small?View.GONE:View.VISIBLE);
        if(hud!=null)hud.setVisibility(!small && overlay && "stream".equals(screen)?View.VISIBLE:View.GONE);
        if(!small)fullscreen();
    }
    private void openSystemKeyboard(){
        if(editor!=null || input==null || isInPictureInPictureMode())return;
        if(video.hasPointerCapture())video.releasePointerCapture();
        controls.release();
        final Input target=input;
        final Stream session=stream;
        LinearLayout body=new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setBackground(box(CARD,BORDER,14));
        body.setPadding(dp(12),dp(10),dp(12),dp(10));
        EditText field=new EditText(this);
        field.setHint("Metni kontrol et ve gönder");
        field.setSingleLine(true);
        field.setTextColor(INK);field.setHintTextColor(MUTED);
        field.setBackground(box(SIDEBAR,BORDER,10));
        field.setPadding(dp(12),dp(9),dp(12),dp(9));
        field.setSaveEnabled(false);
        field.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        field.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        field.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI |
            android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING |
            android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
        body.addView(field,-1,-2);
        AlertDialog dialog=new AlertDialog.Builder(this).setView(body).create();
        editor=dialog;
        LinearLayout actions=row();
        cell(actions,button("Yapıştır",()->{
            if(!field.onTextContextMenuItem(android.R.id.pasteAsPlainText))
                Toast.makeText(this,"Panoda metin bulunamadı.",Toast.LENGTH_SHORT).show();
        }));
        cell(actions,button("Kopyala",()->{
            if(field.length()==0)return;
            if(!field.hasSelection())field.selectAll();
            field.onTextContextMenuItem(android.R.id.copy);
        }));
        cell(actions,button("Kapat",dialog::dismiss));
        body.addView(actions);
        LinearLayout send=row();
        Runnable paste=()->{
            if(session!=stream || target!=input)return;
            String value=field.getText().toString();
            if(value.isEmpty())return;
            if(value.length()>2048){field.setError("En fazla 2048 karakter gönderilebilir.");return;}
            if(session.paste(value))dialog.dismiss();
            else field.setError("Gönderilemedi. Bağlantıyı kontrol et.");
        };
        cell(send,primaryButton("Gönder",paste));
        cell(send,button("Tuşla yaz",()->{
            if(target!=input || field.length()==0)return;
            String value=field.getText().toString();
            if(!Input.canType(value)){field.setError("En fazla 128 ASCII karakter. Diğer metinler için Gönder’i kullan.");return;}
            for(int i=0;i<value.length();i++)target.typeChar(value.charAt(i));
            dialog.dismiss();
        }));
        cell(send,button("Enter",()->{if(target==input)target.keyPair(13);dialog.dismiss();}));
        body.addView(send);
        field.setOnEditorActionListener((v,action,event)->{
            if(action==android.view.inputmethod.EditorInfo.IME_ACTION_DONE){paste.run();return true;}
            return false;
        });
        dialog.setOnDismissListener(d->{field.setText("");if(editor==dialog)editor=null;});
        dialog.setOnShowListener(d->{
            Window window=dialog.getWindow();
            window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
            window.setGravity(Gravity.TOP);
            window.setLayout(Math.min(dp(520),getResources().getDisplayMetrics().widthPixels),-2);
            field.requestFocus();
            field.post(()->{
                if(editor==dialog && dialog.isShowing())getSystemService(android.view.inputmethod.InputMethodManager.class)
                    .showSoftInput(field,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);
            });
        });
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE |
            WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        dialog.show();
    }
    private void closeSystemKeyboard(){
        if(editor!=null){editor.dismiss();editor=null;}
    }
    private void play(int g,Launch request){
        try{
            if(!initialized){
                PeerConnectionFactory.initialize(PeerConnectionFactory.InitializationOptions.builder(getApplicationContext()).createInitializationOptions());
                initialized=true;
            }
            status.setText("Yayın sunucusuna bağlanılıyor…");
            int res=pref("res",1);
            streamW=WIDTH[res];streamH=HEIGHT[res];
            int scaleIdx=clampIndex(pref("scale",0),SCALING_MODES.length,0);
            video=new SurfaceViewRenderer(this);
            EglBase egl=EglBase.create();
            video.init(egl.getEglBaseContext(),new RendererCommon.RendererEvents(){
                public void onFrameResolutionChanged(int width,int height,int rotation){
                    int rw=(rotation%180!=0)?height:width;
                    int rh=(rotation%180!=0)?width:height;
                    streamW=rw;streamH=rh;
                    later(g,()->{if(input!=null)input.setVideoSize(rw,rh);});
                }
                public void onFirstFrameRendered(){
                    later(g,()->{
                        if(!"queue".equals(screen))return;
                        stream.rendered=true;
                        streamStartMs=SystemClock.elapsedRealtime();
                        screen="stream";
                        root.removeView(loading);
                        loading=null;
                        if(prefs.getBoolean("queue_chime",true)){
                            try{
                                android.media.ToneGenerator tg=new android.media.ToneGenerator(android.media.AudioManager.STREAM_MUSIC,45);
                                tg.startTone(android.media.ToneGenerator.TONE_PROP_ACK,140);
                                ui.postDelayed(tg::release,250);
                            }catch(RuntimeException ignored){}
                        }
                        hud.setVisibility(overlay?View.VISIBLE:View.GONE);
                        hud.setText(formatHud("Performans verileri bekleniyor…"));
                        controls.bringToFront();
                        try{
                            input=new Input(getSystemService(InputManager.class),stream,controls);
                            input.setVideoSize(streamW,streamH);
                            input.setFillScale(scaleIdx==1);
                            float sens=Math.max(50,Math.min(250,pref("touch_sens",100)))/100f;
                            boolean hapticsOn=prefs.getBoolean("haptics",true);
                            input.setTouchOptions(
                                prefs.getBoolean("finger_mouse",true),
                                prefs.getBoolean("finger_mouse_with_pad",true),
                                prefs.getBoolean("direct_click",true),
                                sens,
                                hapticsOn
                            );
                            input.setGamepadMouseMode(prefs.getBoolean("gamepad_mouse",false));
                            int dzIdx=clampIndex(pref("stick_deadzone",1),DEADZONE_VALS.length,1);
                            input.setGamepadOptions(DEADZONE_VALS[dzIdx],prefs.getBoolean("controller_rumble",true));
                            stream.rumbleListener=(lg,sm)->{Input cur=input;if(cur!=null)cur.rumble(lg,sm);};
                            input.onCursorMove=(nx,ny)->ui.post(MainActivity.this::updateMouseOverlay);
                            input.onMouseModeToggle=()->ui.post(()->{
                                Input cur=input;
                                updateMouseOverlay();
                                if(cur!=null)Toast.makeText(MainActivity.this,
                                    cur.isGamepadMouseMode()?"Fare modu • A/R2: Sol • B/L2: Sağ • Sağ/D-pad: Scroll":"Gamepad modu (L3+R3: Fare)",
                                    Toast.LENGTH_SHORT).show();
                            });
                            updateMouseOverlay();
                            if(input.hasGamepad()){
                                Toast.makeText(MainActivity.this,
                                    "Start basılı: Menü • Start+L1: Panel • L3+R3: Fare • Start+Y: Klavye",
                                    Toast.LENGTH_LONG).show();
                            }
                            int scIdx=clampIndex(pref("ctrl_scale",1),CONTROL_SCALES.length,1);
                            controls.setAppearance(CONTROL_SCALES[scIdx]/100f,hapticsOn);
                        }catch(LinkageError e){stopGame("Rust giriş modülü yüklenemedi.");}
                    });
                }
            });
            video.setScalingType(scaleIdx==1?RendererCommon.ScalingType.SCALE_ASPECT_FILL:RendererCommon.ScalingType.SCALE_ASPECT_FIT);
            video.setFocusable(true);
            video.setOnCapturedPointerListener((v,ev)->input!=null && modal==null && input.capturedPointer(ev));
            // Let WebRTC measure the actual fitted video instead of cropping a MATCH_PARENT surface.
            root.addView(video,0,new FrameLayout.LayoutParams(scaleIdx==1?-1:-2,scaleIdx==1?-1:-2,Gravity.CENTER));
            int hudSizeIdx=clampIndex(pref("hud_size",1),HUD_SIZES.length,1);
            int[] hudSizes=tv?new int[]{11,13,15}:new int[]{9,10,12};
            hud=text("WebRTC bağlantısı kuruluyor…",hudSizes[hudSizeIdx],INK);
            int hudOpacity=Math.max(35,Math.min(95,pref("hud_opacity",85)));
            int hudAlpha=Math.round(hudOpacity*2.55f);
            hud.setBackground(box((hudAlpha<<24)|0x0b1018,BORDER,10));
            hud.setPadding(dp(10),dp(7),dp(10),dp(7));
            hud.setLineSpacing(dp(2),1f);
            int hudPosIdx=clampIndex(pref("hud_pos",0),HUD_POSITIONS.length,0);
            int hudGravity=hudPosIdx==1?(Gravity.TOP|Gravity.LEFT):hudPosIdx==2?(Gravity.BOTTOM|Gravity.RIGHT):hudPosIdx==3?(Gravity.BOTTOM|Gravity.LEFT):(Gravity.TOP|Gravity.RIGHT);
            FrameLayout.LayoutParams hp=new FrameLayout.LayoutParams(-2,-2,hudGravity);
            int mv=dp(tv?16:6),mh=dp(tv?20:8);
            hp.setMargins((hudGravity&Gravity.LEFT)!=0?mh:0,(hudGravity&Gravity.TOP)!=0?mv:0,(hudGravity&Gravity.RIGHT)!=0?mh:0,(hudGravity&Gravity.BOTTOM)!=0?mv:0);
            root.addView(hud,hp);
            hud.setVisibility(View.GONE);
            overlay=prefs.getBoolean("overlay",true);
            int codecIdx=clampIndex(pref("codec",0),CODECS.length,0);
            int audioIdx=clampIndex(pref("audio",1),AUDIO_PCT.length,1);
            int kbIdx=clampIndex(pref("kb_lang",0),KB_LANG_CODES.length,0);
            boolean softwareDecoder=pref("decoder",0)==1;
            stream=new Stream(getApplicationContext(),request,WIDTH[res],HEIGHT[res],FPS[pref("fps",1)],pref("rate",20),
                AUDIO_PCT[audioIdx]/100.0,CODECS[codecIdx],softwareDecoder,video,egl,reason->later(g,()->{
                    if(!"queue".equals(screen)){stopGame(reason);return;}
                    if(retry!=null)return;
                    status.setText(reason);
                    offerRetry(g,request);
                }),msg->later(g,()->{lastHudRaw=msg;hud.setText(formatHud(msg));}),msg->later(g,()->{
                    if(retry==null)status.setText(msg);
                }));
            stream.configureStream(prefs.getBoolean("hdr",false),KB_LANG_CODES[kbIdx],KB_LANG_WIN[kbIdx],prefs.getBoolean("force_relay",false));
            ui.postDelayed(()->{
                if(g==generation && "queue".equals(screen) && retry==null){
                    status.setText(stream.waitingFor());
                    offerRetry(g,request);
                }
            },75000);
            float density=getResources().getDisplayMetrics().density;
            video.setOnTouchListener((v,event)->{
                if(input==null || modal!=null || isInPictureInPictureMode())return false;
                if(!event.isFromSource(InputDevice.SOURCE_TOUCHSCREEN) && !stream.visible && !video.hasPointerCapture())
                    video.requestPointerCapture();
                return input.motion(event,v.getWidth(),v.getHeight(),density);
            });
            video.setOnGenericMotionListener((v,event)->input!=null && modal==null && input.motion(event,v.getWidth(),v.getHeight(),density));
            stream.open();
        }catch(Exception | LinkageError ex){stopGame("Yayın başlatılamadı ("+ex.getClass().getSimpleName()+")");}
    }
    private CharSequence formatHud(String raw){
        boolean singleLine=pref("hud_style",0)==1;
        boolean showTimer=prefs.getBoolean("session_timer",true);
        String text=raw;
        if(singleLine)text=raw.replace('\n',' ').replaceAll("\\s{2,}"," • ");
        if(showTimer && streamStartMs>0){
            long s=Math.max(0,(SystemClock.elapsedRealtime()-streamStartMs)/1000L);
            String t=String.format(Locale.US,"%02d:%02d",s/60,s%60);
            text=(singleLine?t+" • ":t+"  |  ")+text;
        }
        SpannableStringBuilder sb=new SpannableStringBuilder();
        sb.append("● ");
        int dotColor=MINT;
        java.util.regex.Matcher lm=java.util.regex.Pattern.compile("%\\s*([1-9][0-9]*)|([1-9][0-9]*)\\s*%").matcher(raw);
        if(lm.find())dotColor=WARN;
        sb.setSpan(new ForegroundColorSpan(dotColor),0,1,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        int start=sb.length();
        sb.append(text);
        int nl=text.indexOf('\n');
        int headerEnd=nl>=0?start+nl:sb.length();
        sb.setSpan(new ForegroundColorSpan(INK),start,headerEnd,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        sb.setSpan(new StyleSpan(Typeface.BOLD),start,headerEnd,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        int fpsIdx=text.indexOf(" FPS");
        if(fpsIdx>0){
            int numStart=Math.max(0,text.lastIndexOf(' ',fpsIdx-1)+1);
            sb.setSpan(new ForegroundColorSpan(MINT),start+numStart,start+fpsIdx+4,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        int mbIdx=text.indexOf(" Mbps");
        if(mbIdx>0){
            int numStart=Math.max(0,text.lastIndexOf(' ',mbIdx-1)+1);
            sb.setSpan(new ForegroundColorSpan(BLUE),start+numStart,start+mbIdx+5,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        if(nl>=0 && headerEnd+1<sb.length()){
            sb.setSpan(new ForegroundColorSpan(SOFT),headerEnd+1,sb.length(),Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        return sb;
    }
    private Button retry;
    private void offerRetry(int g,Launch request){
        retry=primaryButton("Yeniden bağlan",()->reconnect(g,request));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
        lp.topMargin=dp(8);
        ViewGroup host=loadingCard!=null?loadingCard:page;
        host.addView(retry,lp);retry.requestFocus();
    }
    private void reconnect(int g,Launch request){
            if(g!=generation || !"queue".equals(screen))return;
            int next=++generation;
            if(stream!=null)stream.close();
            root.removeView(video);root.removeView(hud);
            if(retry!=null && retry.getParent() instanceof ViewGroup)((ViewGroup)retry.getParent()).removeView(retry);
            retry=null;
            stream=null;
            request.reconnects++;
            status.setText("Aynı oturumun yayın adresi yenileniyor…");
            task=network.submit(()->{
                try{
                    request.refreshAddress();
                    later(next,()->play(next,request));
                }catch(LoginRequired expired){later(next,this::authError);}
                catch(Exception e){
                    later(next,()->{status.setText(error(e));offerRetry(next,request);});
                }
            });
    }
    private void updateMouseOverlay(){
        boolean show=input!=null && input.isGamepadMouseMode() && "stream".equals(screen) && root!=null;
        if(!show){
            if(mouseBadge!=null)mouseBadge.setVisibility(View.GONE);
            if(cursorDot!=null)cursorDot.setVisibility(View.GONE);
            return;
        }
        if(mouseBadge==null){
            mouseBadge=text("● FARE • A/R2: Sol • B/L2: Sağ • Sağ/D-pad: Scroll • L3+R3: Pad",11,INK);
            mouseBadge.setTypeface(Typeface.DEFAULT_BOLD);
            mouseBadge.setBackground(box(0xdc0b121c,MINT,12,1));
            mouseBadge.setPadding(dp(11),dp(5),dp(11),dp(5));
            mouseBadge.setClickable(false);mouseBadge.setFocusable(false);
            FrameLayout.LayoutParams bp=new FrameLayout.LayoutParams(-2,-2,Gravity.TOP|Gravity.CENTER_HORIZONTAL);
            bp.topMargin=dp(tv?16:46);
            root.addView(mouseBadge,bp);
        }
        if(cursorDot==null){
            cursorDot=new View(this);
            GradientDrawable dotBg=new GradientDrawable();
            dotBg.setShape(GradientDrawable.OVAL);
            dotBg.setColor(MINT);
            dotBg.setStroke(Math.max(1,dp(2)),0xffffffff);
            cursorDot.setBackground(dotBg);
            cursorDot.setClickable(false);cursorDot.setFocusable(false);
            int sz=dp(14);
            root.addView(cursorDot,new FrameLayout.LayoutParams(sz,sz,Gravity.LEFT|Gravity.TOP));
        }
        mouseBadge.setVisibility(View.VISIBLE);
        cursorDot.setVisibility(View.VISIBLE);
        mouseBadge.bringToFront();
        cursorDot.bringToFront();
        int sz=dp(14);
        float vx=video!=null?video.getLeft():0f;
        float vy=video!=null?video.getTop():0f;
        float vw=video!=null && video.getWidth()>0?video.getWidth():root.getWidth();
        float vh=video!=null && video.getHeight()>0?video.getHeight():root.getHeight();
        cursorDot.setTranslationX(vx+input.cursorX()*vw-sz/2f);
        cursorDot.setTranslationY(vy+input.cursorY()*vh-sz/2f);
    }
    private void releaseGame(){
        ui.removeCallbacks(startHoldMenu);
        l1Down=false;r1Down=false;startChordUsed=false;
        if(mouseBadge!=null && root!=null)root.removeView(mouseBadge);
        if(cursorDot!=null && root!=null)root.removeView(cursorDot);
        mouseBadge=null;cursorDot=null;
        closeModal();
        closeSystemKeyboard();
        loading=null;
        loadingCard=null;
        retry=null;
        if(video!=null && video.hasPointerCapture())video.releasePointerCapture();
        if(controls!=null){controls.close();controls=null;}
        if(launch!=null)launch.cancelled=true;
        if(input!=null)input.close();
        if(stream!=null)stream.close();
        streamStartMs=0;
        input=null;stream=null;launch=null;task=null;
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }
    private void stopGame(String message){
        Stream.SessionSummary summary=null;
        if(stream!=null && stream.rendered && prefs.getBoolean("show_session_report",true)){
            summary=stream.buildSummary();
        }
        if(message!=null && !message.isEmpty())lastError=message;
        releaseGame();
        library(true);
        if(message!=null && !message.isEmpty()){
            new AlertDialog.Builder(this).setTitle("Yayın").setMessage(message).setPositiveButton("Tamam",null).show();
        }else if(summary!=null && summary.durationSec>=5){
            String body=String.format(Locale.US,
                "Süre: %02d:%02d\nOrt. FPS: %.1f   •   Ort. Hız: %.1f Mbps\nKayıp paket: %s\nCodec: %s%s\nAğ geçidi: %s",
                summary.durationSec/60,summary.durationSec%60,
                summary.avgFps,summary.avgMbps,summary.lost,
                summary.codec,summary.decoder.isEmpty()?"":" • "+summary.decoder,
                summary.gateway);
            showModal("Oturum Özeti",body,new String[]{"Kapat"},new Runnable[]{()->{}});
        }
    }
    private String hudStateName(){
        if(!overlay)return "Kapalı";
        return pref("hud_style",0)==1?"Tek satır":"Ayrıntılı";
    }
    private void cycleHud(boolean showToast){
        if(!overlay){
            overlay=true;
            set("hud_style",0);
        }else if(pref("hud_style",0)==0){
            set("hud_style",1);
        }else{
            overlay=false;
        }
        prefs.edit().putBoolean("overlay",overlay).apply();
        if(hud!=null){
            hud.setVisibility(overlay?View.VISIBLE:View.GONE);
            hud.setText(formatHud(lastHudRaw));
        }
        if(showToast)Toast.makeText(this,"Performans paneli: "+hudStateName(),Toast.LENGTH_SHORT).show();
    }
    private void toggleOverlay(){cycleHud(true);}
    private void closeModal(){
        stopRepeat();
        View restore=modalReturnFocus;
        modalReturnFocus=null;
        if(modal!=null && root!=null)root.removeView(modal);
        modal=null;modalCard=null;
        uiFocus=null;
        if(restore!=null && restore.isAttachedToWindow() && restore.isShown()){
            setUiFocus(restore);
        }
    }
    private void showStoreFilterModal(List<JSONObject> src,List<String> stores,View returnFocus){
        modalReturnFocus=null;
        closeModal();
        closeSystemKeyboard();
        if(video!=null && video.hasPointerCapture())video.releasePointerCapture();
        modalReturnFocus=returnFocus;
        FrameLayout overlayBox=new FrameLayout(this);
        overlayBox.setBackgroundColor(0xa0050912);
        overlayBox.setOnClickListener(v->closeModal());
        LinearLayout card=new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(box(0xf5111924,MINT,14,1));
        card.setPadding(dp(16),dp(14),dp(16),dp(14));
        card.setOnClickListener(v->{});
        LinearLayout header=row();
        TextView head=text("Mağaza filtresi",17,INK);
        head.setTypeface(Typeface.DEFAULT_BOLD);
        head.setPadding(dp(4),dp(2),dp(4),dp(2));
        header.addView(head,new LinearLayout.LayoutParams(0,-2,1));
        TextView closeX=text("×",20,SOFT);
        closeX.setTypeface(Typeface.DEFAULT_BOLD);
        closeX.setGravity(Gravity.CENTER);
        closeX.setBackground(box(0xff182435,BORDER,8));
        closeX.setPadding(dp(10),dp(2),dp(10),dp(2));
        closeX.setOnClickListener(v->closeModal());
        header.addView(closeX);
        card.addView(header);
        TextView sub=text("Tek veya birden fazla mağaza seç",12,MUTED);
        sub.setPadding(dp(4),0,dp(4),dp(8));
        card.addView(sub);
        ScrollView sc=new ScrollView(this);
        LinearLayout listBox=new LinearLayout(this);
        listBox.setOrientation(LinearLayout.VERTICAL);
        int totalCount=src!=null?src.size():0;
        Button[] applyRef=new Button[1];
        Runnable updateApplyLabel=()->{
            if(applyRef[0]!=null){
                applyRef[0].setText(storeFilters.isEmpty()?"Uygula":"Uygula ("+storeFilters.size()+")");
            }
        };
        Button allBtn=chipButton((storeFilters.isEmpty()?"✓  ":"")+"Tümü   ("+totalCount+")",storeFilters.isEmpty(),()->{
            storeFilters.clear();
            positions[tab]=0;
            closeModal();
            if(src!=null)show(src,false);
            else if(filterChip!=null){filterChip.setText("Mağaza: Tümü ▾");styleChip(filterChip,false);}
        });
        allBtn.setGravity(Gravity.LEFT|Gravity.CENTER_VERTICAL);
        allBtn.setPadding(dp(14),dp(8),dp(14),dp(8));
        allBtn.setMinHeight(dp(42));allBtn.setMinimumHeight(dp(42));
        allBtn.setTextSize(14);
        listBox.addView(allBtn,new LinearLayout.LayoutParams(-1,-2));
        Button firstActive=storeFilters.isEmpty()?allBtn:null;
        for(String st:stores){
            int cnt=0;
            if(src!=null)for(JSONObject obj:src){
                for(String gs:gameStores(obj))if(gs.equalsIgnoreCase(st)){cnt++;break;}
            }
            final int countVal=cnt;
            boolean active=false;
            for(String f:storeFilters)if(f.equalsIgnoreCase(st)){active=true;break;}
            Button[] btnRef=new Button[1];
            Button b=chipButton((active?"☑  ":"☐  ")+st+"   ("+countVal+")",active,()->{
                int found=-1;
                for(int i=0;i<storeFilters.size();i++)if(storeFilters.get(i).equalsIgnoreCase(st)){found=i;break;}
                boolean nowOn;
                if(found>=0){storeFilters.remove(found);nowOn=false;}
                else{storeFilters.add(st);nowOn=true;}
                btnRef[0].setText((nowOn?"☑  ":"☐  ")+st+"   ("+countVal+")");
                styleChip(btnRef[0],nowOn);
                allBtn.setText((storeFilters.isEmpty()?"✓  ":"")+"Tümü   ("+totalCount+")");
                styleChip(allBtn,storeFilters.isEmpty());
                updateApplyLabel.run();
                positions[tab]=0;
                if(src!=null)show(src,false);
                else if(filterChip!=null){filterChip.setText("Mağaza: "+storeFilterLabel(storeFilters)+" ▾");styleChip(filterChip,!storeFilters.isEmpty());}
            });
            btnRef[0]=b;
            b.setGravity(Gravity.LEFT|Gravity.CENTER_VERTICAL);
            b.setPadding(dp(14),dp(8),dp(14),dp(8));
            b.setMinHeight(dp(42));b.setMinimumHeight(dp(42));
            b.setTextSize(14);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
            lp.topMargin=dp(6);
            listBox.addView(b,lp);
            if(active && firstActive==null)firstActive=b;
        }
        sc.addView(listBox);
        int rowCount=stores.size()+1;
        int maxH=Math.min(dp(300),Math.round(getResources().getDisplayMetrics().heightPixels*0.52f));
        int estH=rowCount*dp(48);
        card.addView(sc,new LinearLayout.LayoutParams(-1,Math.min(maxH,Math.max(dp(48),estH))));
        LinearLayout actions=row();
        LinearLayout.LayoutParams ap=new LinearLayout.LayoutParams(-1,-2);
        ap.topMargin=dp(10);
        Button clearBtn=button("Temizle",()->{
            storeFilters.clear();
            positions[tab]=0;
            closeModal();
            if(src!=null)show(src,false);
            else if(filterChip!=null){filterChip.setText("Mağaza: Tümü ▾");styleChip(filterChip,false);}
        });
        Button applyBtn=primaryButton(storeFilters.isEmpty()?"Uygula":"Uygula ("+storeFilters.size()+")",this::closeModal);
        applyRef[0]=applyBtn;
        cell(actions,clearBtn);
        cell(actions,applyBtn);
        card.addView(actions,ap);
        int width=Math.min(dp(360),getResources().getDisplayMetrics().widthPixels-dp(32));
        FrameLayout.LayoutParams cp=new FrameLayout.LayoutParams(width,-2,Gravity.CENTER);
        overlayBox.addView(card,cp);
        modal=overlayBox;
        modalCard=card;
        root.addView(overlayBox,-1,-1);
        overlayBox.bringToFront();
        setUiFocus(firstActive!=null?firstActive:allBtn);
    }
    private void showPickerModal(String title,String[] labels,String[] counts,int selectedIndex,java.util.function.IntConsumer onPick,View returnFocus){
        modalReturnFocus=null;
        closeModal();
        closeSystemKeyboard();
        if(video!=null && video.hasPointerCapture())video.releasePointerCapture();
        modalReturnFocus=returnFocus;
        FrameLayout overlayBox=new FrameLayout(this);
        overlayBox.setBackgroundColor(0xa0050912);
        overlayBox.setOnClickListener(v->closeModal());
        LinearLayout card=new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(box(0xf5111924,MINT,14,1));
        card.setPadding(dp(16),dp(14),dp(16),dp(14));
        card.setOnClickListener(v->{});
        LinearLayout header=row();
        TextView head=text(title,17,INK);
        head.setTypeface(Typeface.DEFAULT_BOLD);
        head.setPadding(dp(4),dp(2),dp(4),dp(2));
        header.addView(head,new LinearLayout.LayoutParams(0,-2,1));
        TextView closeX=text("×",20,SOFT);
        closeX.setTypeface(Typeface.DEFAULT_BOLD);
        closeX.setGravity(Gravity.CENTER);
        closeX.setBackground(box(0xff182435,BORDER,8));
        closeX.setPadding(dp(10),dp(2),dp(10),dp(2));
        closeX.setOnClickListener(v->closeModal());
        header.addView(closeX);
        card.addView(header);
        TextView sub=text("Bir seçenek seç",12,MUTED);
        sub.setPadding(dp(4),0,dp(4),dp(8));
        card.addView(sub);
        ScrollView sc=new ScrollView(this);
        LinearLayout listBox=new LinearLayout(this);
        listBox.setOrientation(LinearLayout.VERTICAL);
        Button selectedBtn=null;
        Button firstBtn=null;
        for(int i=0;i<labels.length;i++){
            final int idx=i;
            boolean active=i==selectedIndex;
            String caption=(active?"✓  ":"")+labels[i]+(counts!=null && i<counts.length?"   ("+counts[i]+")":"");
            Button b=chipButton(caption,active,()->{
                closeModal();
                onPick.accept(idx);
            });
            b.setGravity(Gravity.LEFT|Gravity.CENTER_VERTICAL);
            b.setPadding(dp(14),dp(8),dp(14),dp(8));
            b.setMinHeight(dp(42));b.setMinimumHeight(dp(42));
            b.setTextSize(14);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
            if(i>0)lp.topMargin=dp(6);
            listBox.addView(b,lp);
            if(firstBtn==null)firstBtn=b;
            if(active)selectedBtn=b;
        }
        sc.addView(listBox);
        int maxH=Math.min(dp(340),Math.round(getResources().getDisplayMetrics().heightPixels*0.60f));
        int estH=labels.length*dp(48);
        card.addView(sc,new LinearLayout.LayoutParams(-1,Math.min(maxH,Math.max(dp(48),estH))));
        int width=Math.min(dp(340),getResources().getDisplayMetrics().widthPixels-dp(32));
        FrameLayout.LayoutParams cp=new FrameLayout.LayoutParams(width,-2,Gravity.CENTER);
        overlayBox.addView(card,cp);
        modal=overlayBox;
        modalCard=card;
        root.addView(overlayBox,-1,-1);
        overlayBox.bringToFront();
        setUiFocus(selectedBtn!=null?selectedBtn:firstBtn);
    }
    private void showModal(String title,String message,String[] labels,Runnable[] actions){
        modalReturnFocus=null;
        closeModal();
        closeSystemKeyboard();
        if(video!=null && video.hasPointerCapture())video.releasePointerCapture();
        FrameLayout overlayBox=new FrameLayout(this);
        overlayBox.setBackgroundColor(0xa0050912);
        overlayBox.setOnClickListener(v->closeModal());
        LinearLayout card=new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(box(0xf5111924,MINT,14,1));
        card.setPadding(dp(16),dp(14),dp(16),dp(14));
        card.setOnClickListener(v->{});
        TextView head=text(title,17,INK);
        head.setTypeface(Typeface.DEFAULT_BOLD);
        head.setPadding(dp(4),dp(2),dp(4),dp(4));
        card.addView(head);
        if(message!=null && !message.isEmpty()){
            TextView msg=text(message,13,SOFT);
            msg.setPadding(dp(4),0,dp(4),dp(8));
            card.addView(msg);
        }
        Button first=null;
        for(int i=0;i<labels.length;i++){
            Runnable act=actions[i];
            String cap=labels[i];
            boolean isDanger=cap.contains("Sonlandır") || cap.contains("sonlandır");
            Button b=isDanger?dangerButton(cap,()->{closeModal();act.run();})
                :(i==0?primaryButton(cap,()->{closeModal();act.run();}):button(cap,()->{closeModal();act.run();}));
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
            lp.topMargin=dp(6);
            card.addView(b,lp);
            if(first==null)first=b;
        }
        FrameLayout.LayoutParams cp=new FrameLayout.LayoutParams(dp(300),-2,Gravity.CENTER);
        overlayBox.addView(card,cp);
        modal=overlayBox;
        modalCard=card;
        root.addView(overlayBox,-1,-1);
        overlayBox.bringToFront();
        setUiFocus(first);
    }
    private void streamMenu(){
        if(!"stream".equals(screen) || modal!=null)return;
        boolean gm=input!=null && input.isGamepadMouseMode();
        String gameName=activeGame!=null?activeGame.name:"";
        if(gameName.isEmpty() && launch!=null)for(List<JSONObject> games:cache.values())
            for(JSONObject game:games)if(id(game)==launch.app)gameName=title(game);
        String sub=(gameName.isEmpty()?"":gameName+"  •  ")+(gm?"Fare Modu":"Gamepad Modu");
        showModal("Oturum Menüsü",sub,
            new String[]{
                "Oyuna dön",
                "Kontrol: "+(gm?"Fare Modu → Gamepad":"Gamepad → Fare Modu"),
                "Sanal klavye",
                "Performans paneli: "+hudStateName(),
                "Oyuna Esc gönder",
                "Yayından ayrıl",
                "Oturumu sonlandır"
            },
            new Runnable[]{
                ()->{},
                ()->{
                    if(input!=null){
                        boolean next=!input.isGamepadMouseMode();
                        input.setGamepadMouseMode(next);
                        prefs.edit().putBoolean("gamepad_mouse",next).apply();
                        updateMouseOverlay();
                    }
                },
                ()->{
                    if(!tv)openSystemKeyboard();
                    else if(controls!=null)controls.openKeyboard();
                },
                this::toggleOverlay,
                ()->{if(input!=null)input.keyPair(27);},
                ()->stopGame(""),
                ()->{if(launch!=null)confirmEnd(launch.app,launch.sid);}
            });
    }
    private void confirmEnd(long game,String sid){
        Stream current=stream;
        int screenId=generation;
        if(sid.isEmpty())return;
        showModal("Oturumu sonlandır?",
            "Oyun kapatılacak. Kaydedilmemiş ilerleme kaybolabilir.",
            new String[]{"Vazgeç","Sonlandır"},
            new Runnable[]{
                ()->{},
                ()->{
                    if(screenId!=generation || current!=stream)return;
                    if(current==null && (activeGame==null || !sid.equals(activeGame.session)))return;
                    int g=reset("ending");
                    boolean sent=current!=null && current.terminate();
                    releaseGame();
                    page.setGravity(Gravity.CENTER);
                    LinearLayout endCard=new LinearLayout(this);
                    endCard.setOrientation(LinearLayout.VERTICAL);
                    endCard.setGravity(Gravity.CENTER_HORIZONTAL);
                    endCard.setBackground(cardBox());
                    endCard.setPadding(dp(24),dp(22),dp(24),dp(22));
                    ProgressBar spin=new ProgressBar(this);
                    spin.getIndeterminateDrawable().setColorFilter(MINT,PorterDuff.Mode.SRC_IN);
                    LinearLayout.LayoutParams sp=new LinearLayout.LayoutParams(dp(44),dp(44));
                    sp.bottomMargin=dp(12);
                    endCard.addView(spin,sp);
                    status.setGravity(Gravity.CENTER);status.setTextSize(14);status.setTextColor(INK);
                    endCard.addView(status);status.setText("Oturum sonlandırılıyor…");
                    page.addView(endCard,new LinearLayout.LayoutParams(Math.min(dp(340),getResources().getDisplayMetrics().widthPixels-dp(32)),-2));
                    network.execute(()->{
                        if(current!=null){
                            if(sent)try{Thread.sleep(350);}catch(InterruptedException ignored){}
                            current.hangup();
                        }
                        try{
                            Launch.endSession(cloud::call,game,sid,()->Thread.sleep(1200),sent?null:Stream::terminateRemote);
                            later(g,()->{
                                activeGame=null;
                                library(true);
                                Toast.makeText(this,"Oturum sonlandırıldı.",Toast.LENGTH_SHORT).show();
                            });
                        }catch(LoginRequired expired){later(g,this::authError);}
                        catch(Exception e){
                            later(g,()->stopGame("Oturumun sonlandırıldığı doğrulanamadı. "+error(e)));
                        }
                    });
                }
            });
    }
    @Override public void onBackPressed(){
        if("ending".equals(screen))return;
        if(modal!=null)closeModal();
        else if(signIn!=null)closeSignIn();
        else if("stream".equals(screen))streamMenu();
        else if("queue".equals(screen))stopGame("");
        else if("detail".equals(screen) || "settings".equals(screen))library(true);
        else super.onBackPressed();
    }
    @Override public boolean dispatchTouchEvent(MotionEvent e){
        if(e.getActionMasked()==MotionEvent.ACTION_DOWN && e.isFromSource(InputDevice.SOURCE_TOUCHSCREEN)){
            if(modal==null && !"stream".equals(screen) && uiFocus!=null){stopRepeat();setUiFocus(null);}
        }else if(controls!=null && e.getActionMasked()==MotionEvent.ACTION_DOWN && e.isFromSource(InputDevice.SOURCE_MOUSE)){
            controls.show(false);
        }
        return super.dispatchTouchEvent(e);
    }
    @Override public boolean dispatchKeyEvent(KeyEvent e){
        int k=e.getKeyCode();
        if(modal!=null){
            if(k==KeyEvent.KEYCODE_DPAD_UP || k==KeyEvent.KEYCODE_DPAD_DOWN ||
               k==KeyEvent.KEYCODE_DPAD_LEFT || k==KeyEvent.KEYCODE_DPAD_RIGHT){
                if(e.getAction()==KeyEvent.ACTION_DOWN)navigateUi(k);
                return true;
            }
            if(k==KeyEvent.KEYCODE_BUTTON_A || k==KeyEvent.KEYCODE_DPAD_CENTER || k==KeyEvent.KEYCODE_ENTER){
                if(e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0)activateUi();
                return true;
            }
            if(k==KeyEvent.KEYCODE_BUTTON_B || k==KeyEvent.KEYCODE_ESCAPE || k==KeyEvent.KEYCODE_BACK){
                if(e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0)closeModal();
                return true;
            }
            return true;
        }
        if(controls!=null && e.getAction()==KeyEvent.ACTION_DOWN && e.getDevice()!=null &&
            !e.getDevice().isVirtual() && !controls.keyboardVisible() &&
            (e.getDevice().getKeyboardType()==InputDevice.KEYBOARD_TYPE_ALPHABETIC
            || e.isFromSource(InputDevice.SOURCE_GAMEPAD)))controls.show(false);
        if(k==KeyEvent.KEYCODE_BACK){
            if("stream".equals(screen) && e.isFromSource(InputDevice.SOURCE_MOUSE))return true;
            if(e.getAction()==KeyEvent.ACTION_UP && !e.isCanceled())onBackPressed();
            return true;
        }
        if("stream".equals(screen)){
            if(k==KeyEvent.KEYCODE_BUTTON_SELECT)selectDown=e.getAction()==KeyEvent.ACTION_DOWN;
            if(k==KeyEvent.KEYCODE_BUTTON_L1)l1Down=e.getAction()==KeyEvent.ACTION_DOWN;
            if(k==KeyEvent.KEYCODE_BUTTON_R1)r1Down=e.getAction()==KeyEvent.ACTION_DOWN;
            if(k==KeyEvent.KEYCODE_BUTTON_START){
                if(e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0){
                    startDown=true;startChordUsed=false;
                    ui.removeCallbacks(startHoldMenu);
                    ui.postDelayed(startHoldMenu,550);
                }else if(e.getAction()==KeyEvent.ACTION_UP){
                    boolean used=startChordUsed;
                    startDown=false;startChordUsed=false;
                    ui.removeCallbacks(startHoldMenu);
                    if(used)return true;
                }
            }
            if(startDown && (selectDown || (l1Down && r1Down))){
                startChordUsed=true;
                selectDown=false;
                ui.removeCallbacks(startHoldMenu);
                streamMenu();
                return true;
            }
            if(startDown && k==KeyEvent.KEYCODE_BUTTON_L1 && !r1Down && e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0){
                startChordUsed=true;
                ui.removeCallbacks(startHoldMenu);
                cycleHud(true);
                return true;
            }
            if(startDown && k==KeyEvent.KEYCODE_BUTTON_Y && e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0){
                startChordUsed=true;
                ui.removeCallbacks(startHoldMenu);
                if(!tv)openSystemKeyboard();
                else if(controls!=null)controls.openKeyboard();
                return true;
            }
            if(startDown && k==KeyEvent.KEYCODE_BUTTON_THUMBR && e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0){
                startChordUsed=true;
                ui.removeCallbacks(startHoldMenu);
            }
            if(k==KeyEvent.KEYCODE_MENU || k==KeyEvent.KEYCODE_F10 || k==KeyEvent.KEYCODE_BUTTON_MODE){
                if(e.getAction()==KeyEvent.ACTION_UP)streamMenu();return true;
            }
            if(k==KeyEvent.KEYCODE_F3){
                if(e.getAction()==KeyEvent.ACTION_UP)toggleOverlay();return true;
            }
            if(input!=null && input.key(e))return true;
            if(k==KeyEvent.KEYCODE_BUTTON_B){if(e.getAction()==KeyEvent.ACTION_UP)streamMenu();return true;}
        }else if(!"ending".equals(screen) && signIn==null){
            if(k==KeyEvent.KEYCODE_DPAD_UP || k==KeyEvent.KEYCODE_DPAD_DOWN ||
               k==KeyEvent.KEYCODE_DPAD_LEFT || k==KeyEvent.KEYCODE_DPAD_RIGHT){
                if(uiFocus instanceof EditText && uiFocus.hasFocus() &&
                   (k==KeyEvent.KEYCODE_DPAD_LEFT || k==KeyEvent.KEYCODE_DPAD_RIGHT)){
                    return super.dispatchKeyEvent(e);
                }
                if(e.getAction()==KeyEvent.ACTION_DOWN)navigateUi(k);
                return true;
            }
            if(k==KeyEvent.KEYCODE_BUTTON_A ||
               ((k==KeyEvent.KEYCODE_DPAD_CENTER || k==KeyEvent.KEYCODE_ENTER) && uiFocus!=null && !(uiFocus instanceof EditText))){
                if(e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0)activateUi();
                return true;
            }
            if(k==KeyEvent.KEYCODE_BUTTON_B || k==KeyEvent.KEYCODE_ESCAPE){
                if(e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0)onBackPressed();
                return true;
            }
            if(k==KeyEvent.KEYCODE_BUTTON_L1 && e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0){
                if("library".equals(screen) && tab>0){remember();tab--;library(true);return true;}
                if("settings".equals(screen)){
                    if(settingsTab.ordinal()>0){settingsTab=SettingsTab.values()[settingsTab.ordinal()-1];settings();}
                    else library(false);
                    return true;
                }
            }
            if(k==KeyEvent.KEYCODE_BUTTON_R1 && e.getAction()==KeyEvent.ACTION_DOWN && e.getRepeatCount()==0){
                if("library".equals(screen)){
                    remember();
                    if(tab<2){tab++;library(true);}else settings();
                    return true;
                }
                if("settings".equals(screen) && settingsTab.ordinal()+1<SettingsTab.values().length){
                    settingsTab=SettingsTab.values()[settingsTab.ordinal()+1];settings();return true;
                }
            }
        }
        return super.dispatchKeyEvent(e);
    }
    @Override public boolean dispatchGenericMotionEvent(MotionEvent e){
        boolean padMotion=e.isFromSource(InputDevice.SOURCE_JOYSTICK) ||
            e.isFromSource(InputDevice.SOURCE_GAMEPAD) || e.isFromSource(InputDevice.SOURCE_DPAD);
        if(modal!=null){
            if(padMotion){
                int dir=heldDirection(heldDir,e.getAxisValue(MotionEvent.AXIS_X),e.getAxisValue(MotionEvent.AXIS_Y),
                    e.getAxisValue(MotionEvent.AXIS_HAT_X),e.getAxisValue(MotionEvent.AXIS_HAT_Y));
                if(dir==0)stopRepeat();
                else if(dir!=heldDir){stopRepeat();heldDir=dir;navigateUi(dir);ui.postDelayed(repeatMove,320);}
                return true;
            }
            return true;
        }
        if(controls!=null && !controls.keyboardVisible() && (e.isFromSource(InputDevice.SOURCE_MOUSE) ||
            (e.isFromSource(InputDevice.SOURCE_JOYSTICK) && (Math.abs(e.getX())>.2 || Math.abs(e.getY())>.2))))
            controls.show(false);
        if(padMotion){
            if(input!=null)return input.motion(e,video.getWidth(),video.getHeight(),getResources().getDisplayMetrics().density);
            if(!"ending".equals(screen) && signIn==null){
                int dir=heldDirection(heldDir,e.getAxisValue(MotionEvent.AXIS_X),e.getAxisValue(MotionEvent.AXIS_Y),
                    e.getAxisValue(MotionEvent.AXIS_HAT_X),e.getAxisValue(MotionEvent.AXIS_HAT_Y));
                if(dir==0)stopRepeat();
                else if(dir!=heldDir){stopRepeat();heldDir=dir;navigateUi(dir);ui.postDelayed(repeatMove,320);}
                return true;
            }
        }
        return super.dispatchGenericMotionEvent(e);
    }
    @Override protected void onStart(){
        super.onStart();
        boolean returning=isStopped;
        isStopped=false;
        if(returning && pendingUpdateFile!=null && availableUpdate!=null && getPackageManager().canRequestPackageInstalls()){
            installDownloadedApk(pendingUpdateFile,availableUpdate);
        }
        if(returning && "library".equals(screen))refreshActive(generation);
    }
    @Override protected void onStop(){
        isStopped=true;
        stopRepeat();
        ui.removeCallbacks(startHoldMenu);
        selectDown=false;startDown=false;l1Down=false;r1Down=false;startChordUsed=false;
        if(launch!=null)stopGame("");
        super.onStop();
    }
    @Override protected void onDestroy(){
        covers.close();
        generation++;
        stopRepeat();
        if(launch!=null)releaseGame();
        else if(task!=null)task.cancel(true);
        ui.removeCallbacksAndMessages(null);
        network.shutdown();
        updateExecutor.shutdownNow();
        speedExecutor.shutdownNow();
        closeSignIn();
        super.onDestroy();
    }
}
