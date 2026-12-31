; 앱을 설치하고 지울 때 할 일. tauri.conf.json의 installerHooks가 설치 프로그램에 넣는다.

; 이 앱의 바로 가기에 아이콘이 있는 곳을 적음. 방금 적었으면 $R9가 1. 사용자가 고른 아이콘은 그대로 둠
; 적지 않으면 작업 표시줄에 흰 종이가 나올 수 있음. Windows가 프로그램 파일이 아니라
; 그때 읽은 바로 가기를 아이콘의 자리로 기억하기도 하는데, 그 바로 가기가 없어지면 꺼낼 곳이 없음
; 차례(0)가 아니라 번호(-32512)로 적어야 늘 프로그램 파일을 기억함
; 아이콘을 새로 그린 버전에서는 다시 읽으라고 알려야(SHCNE_ASSOCCHANGED) 옛 그림이 남지 않음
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
  ; 작업 표시줄은 바로 가기가 바뀐 것을 4초쯤 뒤에 알아챔. 그 전에 앱을 켜면 옛 아이콘이 나옴
  ${If} $R9 = 1
  ${AndIf} $UpdateMode = 1
    Sleep 6000
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; 기본 탐색기로 지정해 두었으면 원래대로 돌림. 업데이트할 때는 그대로 둠
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --restore-explorer'
  ${EndIf}
!macroend
