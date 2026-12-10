; GitPurr NSIS installer hooks (see bundle.windows.nsis.installerHooks).
;
; - NSIS_HOOK_PREINSTALL: refuses to "install" into a folder the installer cannot write to
;   (it used to look successful while copying nothing). Interactive runs get a clear error;
;   silent/passive/update runs relaunch themselves elevated instead, so updating an install
;   made by an administrator works from a regular session.
; - NSIS_HOOK_POSTINSTALL: offers to install Git (interactive installs only).
;
; This file is saved as UTF-8 with BOM, which NSIS needs to read non-ASCII characters.
; Language is chosen at runtime ($LANGUAGE 1034 = Spanish, anything else = English), because
; the hooks are included before the language files are loaded.

!macro GitPurrPickText OUTVAR ENGLISH SPANISH
  ${If} $LANGUAGE = 1034
    StrCpy ${OUTVAR} "${SPANISH}"
  ${Else}
    StrCpy ${OUTVAR} "${ENGLISH}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Write test: create the folder and a temporary file in it.
  CreateDirectory "$INSTDIR"
  ClearErrors
  FileOpen $R8 "$INSTDIR\.gitpurr-write-test" w
  ${If} ${Errors}
    StrCpy $R8 "unwritable"
  ${Else}
    FileClose $R8
    Delete "$INSTDIR\.gitpurr-write-test"
    StrCpy $R8 ""
  ${EndIf}

  ${If} $R8 == "unwritable"
    ${GetParameters} $R9
    ClearErrors
    ${GetOptions} $R9 "/ELEVATED" $R7
    ${If} ${Errors}
      StrCpy $R7 "no"
    ${Else}
      StrCpy $R7 "yes"
    ${EndIf}

    ; Unattended (silent, passive or update) and not yet elevated: relaunch elevated with
    ; the same arguments. Interactive runs fall through to the error below.
    ${If} $R7 == "no"
      ${If} ${Silent}
      ${OrIf} $PassiveMode = 1
      ${OrIf} $UpdateMode = 1
        ClearErrors
        ExecShell "runas" "$EXEPATH" '$R9 /ELEVATED /D=$INSTDIR'
        ${IfNot} ${Errors}
          Quit
        ${EndIf}
      ${EndIf}
    ${EndIf}

    !insertmacro GitPurrPickText $R6 \
      "GitPurr cannot write to:$\r$\n$INSTDIR$\r$\n$\r$\nThis folder needs administrator rights. Run the installer again and choose $\"All users$\" (it will ask for permission), or pick a folder you own." \
      "GitPurr no puede escribir en:$\r$\n$INSTDIR$\r$\n$\r$\nEsta carpeta requiere permisos de administrador. Ejecuta el instalador de nuevo y elige $\"Todos los usuarios$\" (pedirá permiso), o elige una carpeta propia."
    ${If} ${Silent}
      !insertmacro WriteErrorToConsole "$R6"
    ${EndIf}
    MessageBox MB_OK|MB_ICONSTOP "$R6" /SD IDOK
    Abort "$R6"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
  ${AndIf} $UpdateMode <> 1
    ; Is git available? Either on PATH or in the default Git for Windows folders.
    nsExec::ExecToStack 'cmd /c where git'
    Pop $R0
    Pop $R1
    ${If} $R0 <> 0
      ${If} ${FileExists} "$PROGRAMFILES64\Git\cmd\git.exe"
      ${OrIf} ${FileExists} "$PROGRAMFILES32\Git\cmd\git.exe"
      ${OrIf} ${FileExists} "$LOCALAPPDATA\Programs\Git\cmd\git.exe"
        StrCpy $R0 0
      ${EndIf}
    ${EndIf}

    ${If} $R0 <> 0
      !insertmacro GitPurrPickText $R2 \
        "GitPurr needs Git. Install it now?" \
        "GitPurr necesita Git. ¿Instalarlo ahora?"
      MessageBox MB_YESNO|MB_ICONQUESTION "$R2" /SD IDNO IDNO gitpurr_git_done
      ClearErrors
      ExecWait 'winget install --id Git.Git -e --source winget --accept-package-agreements --accept-source-agreements' $R3
      ${If} ${Errors}
      ${OrIf} $R3 <> 0
        ; winget is missing or failed: let the user download Git manually.
        ExecShell "open" "https://git-scm.com/download/win"
      ${EndIf}
      gitpurr_git_done:
    ${EndIf}
  ${EndIf}
!macroend
