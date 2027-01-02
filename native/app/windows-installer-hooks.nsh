; Before uninstalling, the agents' hooks are taken out of their settings: none may stay behind to start a program that
; is gone. An update keeps them.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --agent-hook remove'
  ${EndIf}
!macroend
