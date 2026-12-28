/** 진짜 Windows에서 사람 대신 키와 마우스를 누르고, 화면에 무엇이 떠 있는지 본다. 설치해서 켜 보는 시험만 쓴다. */

import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync } from 'node:fs';
import { basename, join } from 'node:path';

export const SHOTS = join(import.meta.dirname, '../node_modules/.installed');
/** Win+E를 누르면 불리는 것 */
const WIN_E = 'CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}';

const encode = (script: string) => Buffer.from(script, 'utf16le').toString('base64');
/** 시험을 PowerShell 7에서 돌리면 거기 딸린 모듈의 자리까지 물려받는다. Windows의 PowerShell은 그 모듈을 쓰지 못한다. */
const ENV = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.toLowerCase() !== 'psmodulepath'));

/** 안 되면 까닭을 알리고 멈춘다. 찾은 것이 없는 것은 안 된 것이 아니므로, 끝까지 왔으면 `exit 0`으로 알린다. */
export function powershell(script: string): string {
  const all = `$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    try { ${script}
    exit 0 } catch { [Console]::Error.WriteLine(($_ | Out-String)); exit 1 }`;
  const { status, stdout, stderr } = spawnSync('powershell', ['-NoProfile', '-Sta', '-EncodedCommand', encode(all)], { encoding: 'utf8', env: ENV });
  if (status !== 0) throw new Error(stderr || stdout || 'PowerShell이 대답하지 않았습니다');
  return stdout.trim();
}
const lines = (text: string) => text.split(/\r?\n/).filter(Boolean);

/** 날짜까지 그대로 베낀다. node의 `cpSync`는 영어 Windows에서 한글 경로를 만나면 시험하던 프로그램째 죽거나, 깨진 이름으로 베낀다. */
function copyAll(from: string, to: string) {
  if (!statSync(from).isDirectory()) return copyFileSync(from, to);
  mkdirSync(to, { recursive: true });
  for (const name of readdirSync(from)) copyAll(join(from, name), join(to, name));
}

/** 원래 탐색기는 그 Windows의 글자로 적을 수 없는 이름을 압축하지 않는다. GitHub의 Windows는 영어라서, 경로까지 모두 영어인 폴더를 빌려 쓴다. */
function inPlainFolder(work: (dir: string) => void) {
  const dir = mkdtempSync('C:\\zip-');
  try {
    work(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/**
 * 원래 탐색기의 ‘압축(ZIP) 폴더’로 만든다. 탐색기는 시키면 바로 대답하고 뒤에서 하므로, 하나씩 다 들어갈 때까지 기다린다.
 * 못 하는 것이 있어도 알리지 않으므로 들어간 수를 센다. 못 했으면 `false`
 */
export function zipByExplorer(from: string[], zip: string): boolean {
  let done = false;
  inPlainFolder((dir) => {
    for (const path of from) copyAll(path, join(dir, basename(path)));
    const made = join(dir, 'made.zip');
    done = powershell(`
      [IO.File]::WriteAllBytes('${made}', [byte[]](0x50, 0x4B, 5, 6 + ,0 * 18))
      $folder = (New-Object -ComObject Shell.Application).NameSpace('${made}')
      $count = 0
      foreach ($one in @(${from.map((path) => `'${join(dir, basename(path))}'`).join(', ')})) {
        $folder.CopyHere($one, 0x614)
        $count++
        for ($i = 0; $i -lt 200; $i++) {
          Start-Sleep -Milliseconds 100
          try { if ($folder.Items().Count -ge $count) { [IO.File]::Open('${made}', 'Open', 'ReadWrite', 'None').Close(); break } } catch {}
        }
      }
      $folder.Items().Count`) === String(from.length);
    if (done) copyFileSync(made, zip);
  });
  return done;
}

/** 원래 탐색기로 푼다. `names`가 모두 나올 때까지 기다리고, 그 이름대로 나오지 않으면 `false` */
export function unzipByExplorer(zip: string, to: string, names: string[]): boolean {
  inPlainFolder((dir) => {
    const [box, out] = [join(dir, 'box.zip'), join(dir, 'out')];
    copyFileSync(zip, box);
    mkdirSync(out);
    powershell(`
      $shell = New-Object -ComObject Shell.Application
      $shell.NameSpace('${out}').CopyHere($shell.NameSpace('${box}').Items(), 0x614)
      for ($i = 0; $i -lt 200 -and @(Get-ChildItem -LiteralPath '${out}').Count -lt ${names.length}; $i++) { Start-Sleep -Milliseconds 100 }
      Start-Sleep -Milliseconds 500`);
    copyAll(out, to);
  });
  return names.every((name) => existsSync(join(to, name)));
}

/** 바탕화면째로 찍는다. 화면이 없는 컴퓨터에서는 찍지 못한다. */
export function shootDesktop(name: string): boolean {
  mkdirSync(SHOTS, { recursive: true });
  try {
    powershell(`
      Add-Type -AssemblyName System.Windows.Forms, System.Drawing
      $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
      $image = New-Object Drawing.Bitmap $screen.Width, $screen.Height
      [Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size)
      $image.Save('${join(SHOTS, `${name}.png`)}')`);
    return true;
  } catch {
    return false;
  }
}

/** Windows의 ‘애니메이션 효과’를 켜고 끈다. 원격으로 쓰거나 느린 컴퓨터에서는 꺼져 있기도 하다. */
export function effects(on: boolean) {
  const SPI_SETCLIENTAREAANIMATION = 0x1043;
  powershell(`
    $user = Add-Type -Namespace Win -Name User -PassThru -MemberDefinition '[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action, uint size, IntPtr value, uint update);'
    if (-not $user::SystemParametersInfo(${SPI_SETCLIENTAREAANIMATION}, 0, [IntPtr]${on ? 1 : 0}, 3)) { throw '바꾸지 못했습니다' }`);
}

const HAND = `
Add-Type -Namespace Win -Name Hand -UsingNamespace System.Threading -MemberDefinition '
  [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
  [DllImport("user32.dll")] static extern void mouse_event(uint flags, int x, int y, int data, IntPtr extra);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key, uint how);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
  public static void Press(params byte[] keys) {
    foreach (byte key in keys) keybd_event(key, 0, 0, IntPtr.Zero);
    Thread.Sleep(50);
    for (int i = keys.Length; i-- > 0;) keybd_event(keys[i], 0, 2, IntPtr.Zero);
  }
  // 입력기는 자판의 자리까지 본다. 화살표와 Home은 숫자판에도 같은 자리가 있어 따로 알린다.
  static void Stroke(byte key, uint how) {
    keybd_event(key, (byte)MapVirtualKey(key, 0), how | (key >= 0x21 && key <= 0x2E ? 1u : 0u), IntPtr.Zero); Thread.Sleep(15);
  }
  public static void Type(params byte[] keys) {
    foreach (byte key in keys) Stroke(key, 0);
    for (int i = keys.Length; i-- > 0;) Stroke(keys[i], 2);
    Thread.Sleep(40);
  }
  public static void Point(double x, double y) { SetCursorPos((int)x, (int)y); Thread.Sleep(200); }
  public static void Click() { mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(80); }
  public static void DoubleClick() { Click(); Click(); }
  public static void Wheel(int by) { mouse_event(0x0800, 0, 0, by, IntPtr.Zero); }
  public static int Front() { int process; GetWindowThreadProcessId(GetForegroundWindow(), out process); return process; }
  // Alt를 누르고 있으면 Windows가 다른 프로그램의 창도 앞으로 가져오게 해 준다.
  public static void Raise(IntPtr window) {
    keybd_event(0x12, 0, 0, IntPtr.Zero); SetForegroundWindow(window); keybd_event(0x12, 0, 2, IntPtr.Zero);
    Thread.Sleep(500);
  }
'
$hand = [Win.Hand]
$shell = New-Object -ComObject Shell.Application
function Folders { @($shell.Windows()) | % { $_.Document.Folder.Self.Path } }
function Wait-For($what, [scriptblock]$look) {
  for ($i = 0; $i -lt 75; $i++) { $found = & $look; if ($found) { return $found }; Start-Sleep -Milliseconds 200 }
  throw "$what"
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$is = [Windows.Automation.AutomationElement]
function Has($property, $value) { New-Object Windows.Automation.PropertyCondition($property, $value) }
function Double-Click($window, $x, $y) {
  $hand::Raise([IntPtr]$window.Current.NativeWindowHandle)
  $hand::Point($x, $y)
  $hand::DoubleClick()
}
function Open-Item($window, $name) {
  $item = New-Object Windows.Automation.AndCondition((Has ($is::NameProperty) $name), (Has ($is::ControlTypeProperty) ([Windows.Automation.ControlType]::ListItem)))
  $box = (Wait-For "‘$name’이 보이지 않습니다" { $window.FindFirst('Descendants', $item) }).Current.BoundingRectangle
  Double-Click $window ($box.X + $box.Width / 2) ($box.Y + [Math]::Min(20, $box.Height / 2))
}
# 옛 모양의 창은 목록에 무엇이 있는지 알려 주지 않는다.
function Open-FirstRow($window) {
  $box = (Wait-For '목록이 보이지 않습니다' { $window.FindFirst('Descendants', (Has ($is::ClassNameProperty) 'SysListView32')) }).Current.BoundingRectangle
  Double-Click $window ($box.X + 30) ($box.Y + 34)
}
`;

const FRAME = `${HAND}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Win -Name Frame -MemberDefinition '
  public struct Point { public int X, Y; }
  public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, ref Point point);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, System.Text.StringBuilder name, int size);
  [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  public static IntPtr Seen(string name) {
    IntPtr window = IntPtr.Zero;
    do window = FindWindowEx(IntPtr.Zero, window, name, null); while (window != IntPtr.Zero && !IsWindowVisible(window));
    return window;
  }
  public static bool IsMenuOpen() { return Seen("#32768") != IntPtr.Zero; }
  public static Point Corner(IntPtr window) {
    Rect inside; GetClientRect(window, out inside);
    Point point; point.X = inside.Right; point.Y = 0; ClientToScreen(window, ref point); return point;
  }
  public static string Under(Point point) {
    System.Text.StringBuilder name = new System.Text.StringBuilder(100);
    GetClassName(WindowFromPoint(point), name, 100); return name.ToString();
  }
  public static int Answer(Point point) {
    return (int)SendMessage(WindowFromPoint(point), 0x84, IntPtr.Zero, (IntPtr)(((point.Y & 0xFFFF) << 16) | (point.X & 0xFFFF)));
  }
'
$frame = [Win.Frame]
# 앱에는 두 번 켜지는 것을 막는 창도 있다. 앱의 창을 내려 두면 Windows는 그 창을 앱의 창이라고 알려 준다.
$window = Wait-For '앱의 창이 없습니다' { $seen = $frame::Seen('Tauri Window'); if ($seen -ne [IntPtr]::Zero) { $seen } }
`;

/** 최대화 버튼에 진짜 마우스를 올린 다음 Windows에 물어본 것 */
export interface MaximizeButton {
  /** Windows의 빌드 번호. 11은 22000부터다. */
  build: number;
  /** 마우스 아래에 있는 창 */
  under: string;
  /** 그 창이 무엇이라고 답하는지. 최대화 버튼은 9다. */
  answer: number;
  /** 화면에서 버튼의 그림으로 보이는 점의 수 */
  drawn: number;
}

/** 창의 오른쪽 위에서 가운데에 있는 버튼에 마우스를 올린다. `press`면 누르기까지 한다. */
export const overMaximize = (press = false): MaximizeButton => JSON.parse(powershell(`${FRAME}
  $hand::Raise($window)
  $at = $frame::Corner($window)
  $at.X -= 72; $at.Y += 20
  $hand::Point($at.X, $at.Y)
  Start-Sleep -Milliseconds 300
  $image = New-Object Drawing.Bitmap 40, 32
  [Drawing.Graphics]::FromImage($image).CopyFromScreen($at.X - 20, $at.Y - 16, 0, 0, $image.Size)
  $plain = $image.GetPixel(1, 1).GetBrightness()
  $drawn = 0
  foreach ($x in 0..39) { foreach ($y in 0..31) { if ([Math]::Abs($image.GetPixel($x, $y).GetBrightness() - $plain) -gt 0.15) { $drawn++ } } }
  $seen = @{ build = [Environment]::OSVersion.Version.Build; under = $frame::Under($at); answer = $frame::Answer($at); drawn = $drawn }
  if (${press ? '$true' : '$false'}) { $hand::Click() }
  $seen | ConvertTo-Json -Compress`)) as MaximizeButton;

/** Alt+스페이스바로 연 창 메뉴를 최대화 버튼을 눌러 닫고, 마우스를 치운다. 메뉴가 떠 있는 동안에는 마우스가 어디에 있는지 창이 듣지 못한다. 메뉴가 보였는지 알려 준다. */
export const closeMenuOnMaximize = () => powershell(`${FRAME}
  $hand::Raise($window)
  $at = $frame::Corner($window)
  $hand::Point($at.X - 400, $at.Y + 300)
  $hand::Type(0x12, 0x20)
  Start-Sleep -Milliseconds 300
  $frame::IsMenuOpen()
  $hand::Point($at.X - 72, $at.Y + 20)
  $hand::Click()
  Start-Sleep -Milliseconds 300
  $hand::Point($at.X - 400, $at.Y + 300)`) === 'True';

/** 내려 둔 창을 다시 올린다. */
export const raiseWindow = () => powershell(`${FRAME} [void]$frame::ShowWindow($window, 9); $hand::Raise($window)`);

/** 화면을 그리는 WebView2가 모두 합해 차지한 메모리(MB) */
export const memoryOfPages = () => Math.round(Number(powershell(`((Get-Process msedgewebview2 | Measure-Object WorkingSet64 -Sum).Sum / 1MB).ToString([Globalization.CultureInfo]::InvariantCulture)`)));

/** 화면 한가운데에서 마우스 휠을 세 칸 내린다. */
export const wheel = () => powershell(`${HAND}
  Add-Type -AssemblyName System.Windows.Forms
  $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $hand::Point($screen.Width / 2, $screen.Height / 2)
  $hand::Wheel(-360)`);

/** 맨 앞의 창을 Alt+PrintScreen으로 찍는다. 찍은 것은 복사된다. */
export const captureWindow = () => powershell(`${HAND} $hand::Press(0x12, 0x2C); Start-Sleep -Milliseconds 500`);

/** 진짜 Chrome을 창 없이 켜고 캐시가 생길 때까지 기다린다. 이 컴퓨터에 없으면 켜지 않는다. */
export const openChrome = (cache: string) => powershell(`
  $chrome = "$env:ProgramFiles\\Google\\Chrome\\Application\\chrome.exe"
  if (Test-Path $chrome) {
    Start-Process $chrome '--headless=new', '--no-first-run', "--user-data-dir=\`"$env:LOCALAPPDATA\\Google\\Chrome\\User Data\`"", 'about:blank'
    for ($i = 0; $i -lt 150 -and -not (Test-Path -LiteralPath '${cache}'); $i++) { Start-Sleep -Milliseconds 200 }
    Start-Sleep 2
    (Test-Path -LiteralPath '${cache}') -and [bool](Get-Process chrome -ErrorAction SilentlyContinue)
  }`) === 'True';
export const closeChrome = () => powershell(`
  Get-Process chrome -ErrorAction SilentlyContinue | Stop-Process -Force
  for ($i = 0; $i -lt 50 -and (Get-Process chrome -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 200 }`);

export const KEY = { enter: 0x0D, shift: 0x10, ctrl: 0x11, alt: 0x12, hangul: 0x15, space: 0x20, home: 0x24, up: 0x26, down: 0x28, f2: 0x71, f10: 0x79 };
/** 맨 앞의 창에서 키를 차례로 눌렀다 뗀다. 배열로 준 것은 앞의 키를 누른 채 뒤의 키를 누른다. */
export const typeKeys = (...keys: (number | number[])[]) =>
  powershell(`${HAND} ${keys.map((key) => `$hand::Type(${[key].flat().join(', ')})`).join('; ')}`);

/** 한글 입력기를 넣거나 뺀다. GitHub의 Windows에는 영어 자판만 있다. */
export const useKorean = (on: boolean) => powershell(`
  Set-WinUserLanguageList (New-WinUserLanguageList ${on ? 'ko-KR' : 'en-US'}) -Force
  if (-not (Get-Process ctfmon -ErrorAction SilentlyContinue)) { Start-Process ctfmon }
  Start-Sleep 4`);

/** Win+E */
export const winE = () => powershell(`${HAND} $hand::Press(0x5B, 0x45)`);

/** 맨 앞에 있는 창의 프로그램 */
export const front = () => powershell(`${HAND} (Get-Process -Id $hand::Front()).Name`);

/** 원래 탐색기의 창마다 보고 있는 폴더 */
export const explorers = () => lines(powershell(`${HAND} Folders`));
export const closeExplorers = () => powershell(`${HAND} @($shell.Windows()) | % { $_.Quit() }; [void](Wait-For '탐색기가 닫히지 않습니다' { -not (Folders) })`);

export const desktopFolder = () => powershell(`[Environment]::GetFolderPath('Desktop')`);

const inStartMenu = (name: string) => `$folder = (New-Object -ComObject Shell.Application).NameSpace([Environment]::GetFolderPath('Programs'))
  $link = $folder.ParseName('${name}.lnk').GetLink`;
/** 시작 메뉴의 바로 가기에 적힌 아이콘의 자리. `파일,번호` */
export const iconInStartMenu = (name: string) => powershell(`${inStartMenu(name)}
  $file = ''; $at = $link.GetIconLocation([ref]$file); "$file,$at"`);
export const chooseIconInStartMenu = (name: string, file: string, at: number) => powershell(`${inStartMenu(name)}
  $link.SetIconLocation('${file}', ${at}); $link.Save()`);

/** 바탕화면을 보면서 거기에 있는 것을 연다. */
export const openOnDesktop = (name: string) => powershell(`${HAND}
  $shell.ToggleDesktop(); Start-Sleep 1
  $window = 0
  $desktop = $shell.Windows().FindWindowSW([ref]0, [ref]0, 8, [ref]$window, 1)
  $view = $desktop.Document
  $view.SelectItem($view.Folder.ParseName('${name}'), 0x1D)
  Start-Sleep -Milliseconds 300
  $hand::Press(0x0D)`);

/** 다른 프로그램이 폴더나 디스크를 열어 달라고 할 때처럼 연다. */
export const openFromProgram = (path: string) => powershell(`Start-Process -Verb open -FilePath '${path}'`);

/** 원래 탐색기로 `dir`를 열고 그 창 안의 폴더 `name`을 두 번 누른다. 그런 다음 탐색기의 창마다 보고 있는 폴더 */
export const openInExplorer = (dir: string, name: string) => lines(powershell(`${HAND}
  Start-Process explorer.exe '"${dir}"'
  $window = Wait-For '탐색기가 열리지 않습니다' { @($shell.Windows()) | ? { $_.Document.Folder.Self.Path -eq '${dir}' } | select -First 1 }
  Open-Item ($is::FromHandle([IntPtr]$window.HWND)) '${name}'
  Start-Sleep 2
  Folders`));

/** 다른 프로그램의 ‘열기’ 창에서, `dir`에 하나뿐인 폴더 `name`을 두 번 누른다. 그런 다음 그 창에 보이는 이름들 */
export const openInDialog = (dir: string, name: string, isOldStyle: boolean) => lines(powershell(`${HAND}
  $program = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-Sta', '-EncodedCommand', '${encode(`
    Add-Type -AssemblyName System.Windows.Forms
    $dialog = New-Object Windows.Forms.OpenFileDialog
    $dialog.AutoUpgradeEnabled = $${!isOldStyle}
    $dialog.Title = '고르는 창'
    $dialog.InitialDirectory = '${dir}'
    $dialog.ShowDialog()`)}'
  try {
    $window = Wait-For "‘열기’ 창이 뜨지 않습니다" { $is::RootElement.FindFirst('Children', (Has ($is::NameProperty) '고르는 창')) }
    Start-Sleep 1
    ${isOldStyle ? 'Open-FirstRow $window' : `Open-Item $window '${name}'`}
    Start-Sleep 2
    $window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | % { $_.Current.Name }
  } finally { $program.Kill() }`));

/** 이 사용자의 Windows 설정 가운데 폴더를 여는 방법을 적어 둔 곳 */
export const folderSettings = () => [`Classes\\Directory`, `Classes\\Drive`, `Classes\\${WIN_E}`, 'kr.my-file-explorer']
  .map((key) => spawnSync('reg', ['query', `HKCU\\Software\\${key}`, '/s'], { encoding: 'utf8' }).stdout).join('\n');
