; 앱을 설치하고 지울 때 할 일. tauri.conf.json의 installerHooks가 설치 프로그램에 넣는다.

; 이 앱의 바로 가기에 아이콘이 있는 곳을 적는다. 방금 적었으면 $R9가 1이다. 사용자가 고른 아이콘은 그대로 둔다.
;
; 적어 두지 않으면 작업 표시줄의 아이콘이 흰 종이가 될 수 있다. Windows는 아이콘마다 다시 꺼낼 곳을 기억하는데, 로그인할 때처럼 여럿을
; 한꺼번에 읽으면 프로그램 파일이 아니라 그때 읽은 바로 가기를 적기도 한다. 그것이 고정한 바로 가기였으면, 고정을 푼 다음에는 꺼낼 곳이 없다.
; 앱을 지웠다가 다시 깔아도 그 기억은 남는다. 아이콘을 번호(-32512)로 적으면 늘 프로그램 파일을 기억한다. 차례(0)로 적으면 소용이 없다.
;
; 앱의 아이콘을 새로 그린 버전에서는 Windows에 아이콘을 다시 읽으라고 알려야 한다(SHCNE_ASSOCCHANGED). 알리지 않으면 옛 그림이 남는다.
!macro WriteIconLocation shortcut
  StrCpy $R9 0
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
    ${If} $1 P<> 0
      Push "${shortcut}"
      ${IPersistFile::Load} $1 '(s, ${STGM_READWRITE}).r2'
      ${If} $2 = 0
        ${IShellLink::GetPath} $0 '(.r3, ${MAX_PATH}, 0, ${SLGP_RAWPATH})'
        ${IShellLink::GetIconLocation} $0 '(.r4, ${MAX_PATH}, .r5)'
        ExpandEnvStrings $4 $4
        ${If} $3 == "$INSTDIR\${MAINBINARYNAME}.exe"
        ${AndIfNot} ${FileExists} $4
          Push "$INSTDIR\${MAINBINARYNAME}.exe"
          ${IShellLink::SetIconLocation} $0 '(s, -32512)'
          Push "${shortcut}"
          ${IPersistFile::Save} $1 '(s, 1).r2'
          ${If} $2 = 0
            StrCpy $R9 1
          ${EndIf}
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro WriteIconLocation "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${PRODUCTNAME}.lnk"
  !insertmacro WriteIconLocation "$DESKTOP\${PRODUCTNAME}.lnk"
  !insertmacro WriteIconLocation "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ; 작업 표시줄은 시작 메뉴의 바로 가기가 바뀐 것을 4초쯤 뒤에 안다. 그 전에 앱을 켜면 이번에도 옛 아이콘이 나온다.
  ${If} $R9 = 1
  ${AndIf} $UpdateMode = 1
    Sleep 6000
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; 기본 탐색기로 지정해 두었으면 원래대로 돌린다. 업데이트할 때는 그대로 둔다.
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --restore-explorer'
  ${EndIf}
!macroend
