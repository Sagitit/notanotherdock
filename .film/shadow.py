import ctypes, tkinter as tk, time, winreg, platform, sys
from ctypes import wintypes as w
from PIL import ImageGrab
u,d=ctypes.windll.user32,ctypes.windll.dwmapi
u.SetProcessDPIAware()
print('SHADE build',sys.getwindowsversion(),platform.version(),flush=True)
for a in (0x1025,0x103F):
    print('SHADE spi',hex(a),u.SystemParametersInfoW(a,0,ctypes.c_void_p(1),3),flush=True)
k=winreg.CreateKey(winreg.HKEY_CURRENT_USER,r'Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects'); winreg.SetValueEx(k,'VisualFXSetting',0,winreg.REG_DWORD,1)
x=ctypes.c_int(); u.SystemParametersInfoW(0x1024,0,ctypes.byref(x),0); print('SHADE dropshadow',x.value,flush=True)
def reg(n,v):
    k=winreg.CreateKey(winreg.HKEY_CURRENT_USER,r'Software\Microsoft\Windows\CurrentVersion\Themes\Personalize')
    winreg.SetValueEx(k,n,0,winreg.REG_DWORD,v)
    r=ctypes.c_size_t(); u.SendMessageTimeoutW(0xffff,0x1a,0,'ImmersiveColorSet',2,2000,ctypes.byref(r))
root=tk.Tk(); root.withdraw()
W,H=root.winfo_screenwidth(),root.winfo_screenheight()
bg=tk.Toplevel(root); bg.overrideredirect(True); bg.geometry(f'{W}x{H}+0+0'); bg.configure(bg='white')
def pump(s):
    e=time.time()+s
    while time.time()<e: root.update(); time.sleep(.01)
def hw(t): return u.GetAncestor(t.winfo_id(),2)
def attr(h,v): x=ctypes.c_int(v); return d.DwmSetWindowAttribute(h,20,ctypes.byref(x),4)
pump(.5)
def shot(name,dark,active,late=False,style=None,plain=False):
    t=tk.Toplevel(root); t.geometry('600x400+250+200'); t.configure(bg='#101018')
    t.update_idletasks(); h=hw(t)
    if dark and not late: attr(h,1)
    pump(.4)
    if dark and late: attr(h,1)
    if style: 
        s=u.GetWindowLongW(h,-16); u.SetWindowLongW(h,-16,style(s)); u.SetWindowPos(h,0,0,0,0,0,0x37)
    other=None
    if not active:
        other=tk.Toplevel(root); other.geometry('120x60+0+0'); pump(.3); u.SetForegroundWindow(hw(other))
    else: u.SetForegroundWindow(h)
    pump(1.0)
    r=w.RECT(); d.DwmGetWindowAttribute(h,9,ctypes.byref(r),16)
    im=ImageGrab.grab().convert('L'); mx=(r.left+r.right)//2; my=(r.top+r.bottom)//2
    f=[1,2,4,8,16,24,32,48]
    print(f'SHADE {name:44s} fg={u.GetForegroundWindow()==h!s:5} below',[im.getpixel((mx,r.bottom+i)) for i in f],'right',[im.getpixel((r.right+i,my)) for i in f],flush=True)
    if other: other.destroy()
    t.destroy(); pump(.2)
for app in (1,0):
  for sysl in (1,0):
    reg('AppsUseLightTheme',app); reg('SystemUsesLightTheme',sysl); pump(1.5)
    for dark in (0,1):
      for active in (1,0):
        shot(f'applight={app} syslight={sysl} dark={dark} active={active}',dark,active)
shot('dark set late',1,1,late=True)
shot('dark no caption',1,1,style=lambda s:s&~0xC00000)
shot('dark popup thickframe',1,1,style=lambda s:(s&~0xCF0000)|0x80000000-0x100000000|0x40000)
shot('light no caption',0,1,style=lambda s:s&~0xC00000)
