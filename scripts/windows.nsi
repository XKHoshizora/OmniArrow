; Build via scripts/package_windows.py. Only the private extracted UI runs
; before confirmation. An explicit /S is for unattended, no-launch deployment.
Unicode true
!if /FileExists "${NSISDIR}/Stubs/lzma_solid-amd64-unicode"
Target amd64-unicode
!else
; Some Windows builds of NSIS include only the x86 bootstrapper.
Target x86-unicode
!endif
RequestExecutionLevel user
ManifestDPIAware true
Name "Omni Arrow"
OutFile "OmniArrow-${VERSION}-windows-x64-setup.exe"
Icon "omniarrow.ico"
UninstallIcon "omniarrow.ico"
SetCompressor /SOLID lzma
SetDatablockOptimize on
!include LogicLib.nsh
!include x64.nsh
!include WordFunc.nsh
!include FileFunc.nsh
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\OmniArrow"
!define LOGIN "Software\Microsoft\Windows\CurrentVersion\Run"
!define ROOT "$LOCALAPPDATA\Programs\Omni Arrow"
!define EXE "$INSTDIR\omniarrow.exe"
!define MENU "$SMPROGRAMS\Omni Arrow.lnk"
!define DESK "$DESKTOP\Omni Arrow.lnk"
!define START '"${EXE}" --on-login'
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Omni Arrow"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Omni Arrow Setup"
VIAddVersionKey "LegalCopyright" "Omni Arrow contributors"
Var Passive
Var Page
Var Flags
Var Previous
Var Startup
Var Lock
Var Response
Var PriorVersion
Var Wizard
Var NewMenu
Var NewDesktop
InstallDir "${ROOT}"

!macro init prefix
Function ${prefix}.onInit
    ${IfNot} ${RunningX64}
        SetErrorLevel 1633
        Quit
    ${EndIf}
    SetRegView 64
    SetShellVarContext current
    StrCpy $Passive 0
    IfSilent 0 +2
    StrCpy $Passive 1
    SetSilent silent
    StrCpy $Wizard 0
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\OmniArrow.Setup") p .r9 ?e'
    Pop $0
    StrCpy $Lock $9
    ${If} $0 == 183
    ${OrIf} $Lock == 0
        SetErrorLevel 1618
        Quit
    ${EndIf}
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    ReadRegStr $Previous HKCU "${ARP}" "InstallLocation"
    ReadRegStr $Startup HKCU "${LOGIN}" "Omni Arrow"
    !if "${prefix}" == ""
        ${If} $Previous != ""
            StrCpy $INSTDIR $Previous
        ${EndIf}
    !endif
FunctionEnd
!macroend
!insertmacro init ""
!insertmacro init "un"

; Keep one frontend alive from confirmation to completion. The bootstrapper
; owns the actual process handle, including on cancel or a renderer failure.
!if ${NSIS_PTR_SIZE} == 8
    !define STARTUP_SIZE 104
!else
    !define STARTUP_SIZE 68
!endif
!macro startWizard page
    System::Call 'kernel32::GetCurrentProcessId() i .r7'
    StrCpy $6 '"$PLUGINSDIR\omniarrow.exe" --windows-setup ${page} $Flags "$INSTDIR" $7'
    ; Zeroed STARTUPINFOW and PROCESS_INFORMATION (24 bytes also fits x86).
    System::Call '*(&i${STARTUP_SIZE}) p .r0'
    System::Call '*$0(i ${STARTUP_SIZE})'
    System::Call '*(&i24) p .r1'
    System::Call 'kernel32::CreateProcessW(w "$PLUGINSDIR\omniarrow.exe", w r6, p 0, p 0, i 0, i 0, p 0, p 0, p r0, p r1) i .r2'
    System::Free $0
    ${If} $2 != 0
        System::Call '*$1(p .r3, p .r4)'
        StrCpy $Wizard $3
        System::Call 'kernel32::CloseHandle(p r4)'
    ${EndIf}
    System::Free $1
    ${If} $Wizard == 0
        MessageBox MB_ICONSTOP "Omni Arrow Setup could not open." /SD IDOK
        SetErrorLevel 1603
        Quit
    ${EndIf}
!macroend

; Exchange small stage markers in NSIS's private scratch directory. Choices
; become visible only after the Rust frontend has committed the selected path.
!macro sendStage page
    ClearErrors
    FileOpen $0 "$PLUGINSDIR\${page}.stage" w
    ${If} ${Errors}
        SetErrorLevel 1603
        Quit
    ${EndIf}
    FileClose $0
!macroend

!macro ask page
    ${If} $Wizard == 0
        !insertmacro startWizard "${page}"
    ${Else}
        !insertmacro sendStage "${page}"
    ${EndIf}
    ${Do}
        System::Call 'kernel32::WaitForSingleObject(p $Wizard, i 40) i .r0'
        ${If} $0 != 258
            System::Call 'kernel32::CloseHandle(p $Wizard)'
            SetErrorLevel 1602
            Quit
        ${EndIf}
    ${LoopUntil} ${FileExists} "$PLUGINSDIR\choice"
    ClearErrors
    StrCpy $Response 0
    FileOpen $1 "$PLUGINSDIR\choice" r
    FileRead $1 $Response
    FileClose $1
    Delete "$PLUGINSDIR\choice"
    ${If} ${Errors}
        SetErrorLevel 1603
        Quit
    ${EndIf}
    ${If} $Response < 64
    ${OrIf} $Response > 95
        SetErrorLevel 1602
        Quit
    ${EndIf}
!macroend

!macro show page
    ${If} $Wizard == 0
        ; A conflict can occur before we even ask for confirmation.
        ExecWait '"$PLUGINSDIR\omniarrow.exe" --windows-setup ${page} 0 "$INSTDIR"' $Response
    ${Else}
        !insertmacro sendStage "${page}"
        System::Call 'kernel32::WaitForSingleObject(p $Wizard, i -1)'
        System::Call 'kernel32::GetExitCodeProcess(p $Wizard, *i .r0)'
        StrCpy $Response $0
        System::Call 'kernel32::CloseHandle(p $Wizard)'
        StrCpy $Wizard 0
    ${EndIf}
!macroend

!macro fail page code
    ${If} $Passive == 0
        !insertmacro show "${page}"
    ${EndIf}
    SetErrorLevel ${code}
    Quit
!macroend

!macro rejectLinks path
    System::Call 'kernel32::GetFileAttributesW(w "${path}") i .r0'
    ${If} $0 != -1
        IntOp $0 $0 & 0x400
        IntCmp $0 0 +2
        Goto conflict
    ${EndIf}
!macroend

; Reject aliases, volume roots, network paths and arbitrary parent directories.
; Revalidate after the picker closes. An update always follows the registered copy.
!macro validateRoot
    StrLen $0 $INSTDIR
    ${If} $0 > 200
        Goto conflict
    ${EndIf}
    StrCpy $0 $INSTDIR 2 1
    StrCmp $0 ":\" 0 conflict
    ; NSIS GetFullPathName can fail for a folder that doesn't exist yet.
    System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR", i ${NSIS_MAX_STRLEN}, w .r0, p 0) i .r1'
    IntCmp $1 0 conflict
    StrCmp $0 $INSTDIR 0 conflict
    ${GetFileName} "$INSTDIR" $0
    StrCmp $0 "Omni Arrow" 0 conflict
    StrCpy $1 $INSTDIR 3
    System::Call 'kernel32::GetDriveTypeW(w r1) i .r0'
    ${If} $0 != 2
    ${AndIf} $0 != 3
        Goto conflict
    ${EndIf}
    StrCpy $1 "$INSTDIR"
    check_ancestor:
    !insertmacro rejectLinks "$1"
    ${GetParent} "$1" $2
    StrLen $0 $2
    ${If} $0 > 2
        StrCmp $1 $2 conflict
        StrCpy $1 "$2"
        Goto check_ancestor
    ${EndIf}
    !insertmacro rejectLinks "${EXE}"
    !insertmacro rejectLinks "$INSTDIR\Uninstall.exe"
    !insertmacro rejectLinks "$INSTDIR\LICENSE"
    !insertmacro rejectLinks "$INSTDIR\THIRD-PARTY-NOTICES.txt"
    ${If} $Previous != ""
        ReadRegStr $0 HKCU "${ARP}" "UninstallString"
        StrCmp $0 '"$INSTDIR\Uninstall.exe"' 0 conflict
        ReadRegStr $0 HKCU "${ARP}" "ProductId"
        StrCmp $0 "org.omniarrow.desktop" 0 conflict
    ${EndIf}
!macroend

; Never kill another instance or queue a file replacement for the next boot.
!macro checkRunning
    check_open:
    IfFileExists "${EXE}" 0 checked
    System::Call 'kernel32::CreateFileW(w "${EXE}",i 0x40000000,i 0,p 0,i 3,i 0,p 0) p .r0'
    ${If} $0 == -1
        ${If} $Passive == 1
            SetErrorLevel 32
            Quit
        ${EndIf}
        !insertmacro ask "busy"
        Goto check_open
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
    checked:
!macroend

; Never take over a pre-existing shortcut or delete a user replacement.
!macro checkShortcut which path conflict
    ${If} ${FileExists} "${path}"
        GetFileTime "${path}" $4 $5
        ReadRegStr $6 HKCU "${ARP}" "${which}Stamp"
        StrCmp $6 "$4-$5" +2
        Goto ${conflict}
    ${EndIf}
!macroend

!macro makeShortcut which path
    IfFileExists "${path}" keep_${which}
    CreateShortcut "${path}" "${EXE}" "" "${EXE}" 0 SW_SHOWNORMAL "" "Omni Arrow"
    IfErrors rollback
    StrCpy $New${which} 1
    GetFileTime "${path}" $4 $5
    WriteRegStr HKCU "${ARP}" "${which}Stamp" "$4-$5"
    IfErrors rollback
    keep_${which}:
!macroend

Section "Install"
    StrCpy $Flags 0
    File "omniarrow.exe"
    File "LICENSE"
    File "THIRD-PARTY-NOTICES.txt"
    WriteUninstaller "$PLUGINSDIR\Uninstall.exe"
    StrCpy $Page "install"
    ${If} $Previous == ""
        ReadRegStr $0 HKCU "${ARP}" "DisplayName"
        StrCmp $0 "" 0 conflict
    ${Else}
        StrCmp $Previous "$INSTDIR" 0 conflict
        ReadRegStr $PriorVersion HKCU "${ARP}" "DisplayVersion"
        StrCmp $PriorVersion "" conflict
        ${VersionCompare} "$PriorVersion" "${VERSION}" $1
        StrCmp $1 1 conflict
        StrCpy $Page "update"
        StrCmp $1 0 0 +2
        StrCpy $Page "edit"
        IfFileExists "${DESK}" 0 +2
        StrCpy $Flags 1
    ${EndIf}
    !insertmacro checkShortcut "Menu" "${MENU}" conflict
    !insertmacro checkShortcut "Desktop" "${DESK}" conflict
    ${If} $Startup == '${START}'
        IntOp $Flags $Flags | 2
    ${ElseIf} $Startup != ""
        Goto conflict
    ${EndIf}
    ${If} $Passive == 0
        IntOp $Flags $Flags | 4
        !insertmacro ask "$Page"
        IntOp $Flags $Response & 7
        ${If} $Previous == ""
        ${AndIf} ${FileExists} "$PLUGINSDIR\destination.txt"
            ClearErrors
            FileOpen $1 "$PLUGINSDIR\destination.txt" r
            IfErrors failed
            FileReadUTF16LE $1 $INSTDIR
            FileClose $1
            IfErrors failed
        ${EndIf}
    ${EndIf}
    !insertmacro validateRoot
    ${If} $Previous == ""
        FindFirst $0 $1 "$INSTDIR\*.*"
        inspect_dir:
            StrCmp $1 "" end_dir
            StrCmp $1 "." next_entry
            StrCmp $1 ".." next_entry
            FindClose $0
            Goto conflict
        next_entry:
            FindNext $0 $1
            Goto inspect_dir
        end_dir:
            FindClose $0
    ${EndIf}
    !insertmacro checkRunning
    ; Stage on the same volume. Move prior files aside until publication.
    ClearErrors
    CreateDirectory "$INSTDIR"
    IfErrors failed
    GetTempFileName $8 "$INSTDIR"
    IfErrors failed
    Delete "$8"
    CreateDirectory "$8"
    IfErrors failed
    CopyFiles /SILENT "$PLUGINSDIR\omniarrow.exe" "$8\omniarrow.exe"
    CopyFiles /SILENT "$PLUGINSDIR\Uninstall.exe" "$8\Uninstall.exe"
    CopyFiles /SILENT "$PLUGINSDIR\LICENSE" "$8\LICENSE"
    CopyFiles /SILENT "$PLUGINSDIR\THIRD-PARTY-NOTICES.txt" "$8\THIRD-PARTY-NOTICES.txt"
    IfErrors rollback
    !macro stage file
        IfFileExists "$INSTDIR\${file}" 0 +2
        Rename "$INSTDIR\${file}" "$8\${file}.prev"
        IfErrors rollback
        Rename "$8\${file}" "$INSTDIR\${file}"
        IfErrors rollback
    !macroend
    !insertmacro stage "omniarrow.exe"
    !insertmacro stage "Uninstall.exe"
    !insertmacro stage "LICENSE"
    !insertmacro stage "THIRD-PARTY-NOTICES.txt"
    SetOutPath "$INSTDIR"
    ClearErrors
    WriteRegStr HKCU "${ARP}" "DisplayName" "Omni Arrow"
    WriteRegStr HKCU "${ARP}" "ProductId" "org.omniarrow.desktop"
    WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${ARP}" "Publisher" "Omni Arrow contributors"
    WriteRegStr HKCU "${ARP}" "DisplayIcon" "${EXE}"
    WriteRegStr HKCU "${ARP}" "URLInfoAbout" "https://github.com/XKHoshizora/OmniArrow"
    WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
    WriteRegDWORD HKCU "${ARP}" "NoModify" 1
    WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
    IfErrors rollback
    !insertmacro makeShortcut "Menu" "${MENU}"
    IntOp $0 $Flags & 1
    ${If} $0 != 0
        !insertmacro makeShortcut "Desktop" "${DESK}"
    ${EndIf}
    ClearErrors
    IntOp $0 $Flags & 2
    ${If} $0 != 0
        WriteRegStr HKCU "${LOGIN}" "Omni Arrow" '${START}'
    ${ElseIf} $Startup == '${START}'
        DeleteRegValue HKCU "${LOGIN}" "Omni Arrow"
    ${EndIf}
    IfErrors rollback
    IntOp $0 $Flags & 1
    ${If} $0 == 0
    ${AndIf} ${FileExists} "${DESK}"
        Delete "${DESK}"
        IfErrors rollback
        DeleteRegValue HKCU "${ARP}" "DesktopStamp"
    ${EndIf}
    Delete "$8\omniarrow.exe.prev"
    Delete "$8\Uninstall.exe.prev"
    Delete "$8\LICENSE.prev"
    Delete "$8\THIRD-PARTY-NOTICES.txt.prev"
    RMDir "$8"
    ${If} $Passive == 0
        ${If} $Page == "update"
            !insertmacro show "updated"
        ${Else}
            !insertmacro show "ready"
        ${EndIf}
        ; Launch only on a successful completion with the original opt-in.
        IntOp $0 $Flags & 4
        ${If} $0 != 0
        ${AndIf} $Response == 64
            Exec '"${EXE}"'
        ${EndIf}
    ${EndIf}
    SetErrorLevel 0
    Quit

    rollback:
    SetOutPath "$PLUGINSDIR"
    ${If} $NewMenu == 1
        Delete "${MENU}"
        DeleteRegValue HKCU "${ARP}" "MenuStamp"
    ${EndIf}
    ${If} $NewDesktop == 1
        Delete "${DESK}"
        DeleteRegValue HKCU "${ARP}" "DesktopStamp"
    ${EndIf}
    ${If} $Previous != ""
        WriteRegStr HKCU "${ARP}" "DisplayVersion" "$PriorVersion"
    ${EndIf}
    ReadRegStr $0 HKCU "${LOGIN}" "Omni Arrow"
    ${If} $Startup == '${START}'
    ${AndIf} $0 == ""
        WriteRegStr HKCU "${LOGIN}" "Omni Arrow" '${START}'
    ${ElseIf} $Startup == ""
    ${AndIf} $0 == '${START}'
        DeleteRegValue HKCU "${LOGIN}" "Omni Arrow"
    ${EndIf}
    !macro undo file
        ${If} ${FileExists} "$8\${file}.prev"
            Delete "$INSTDIR\${file}"
            Rename "$8\${file}.prev" "$INSTDIR\${file}"
        ${ElseIf} $Previous == ""
            Delete "$INSTDIR\${file}"
        ${EndIf}
        Delete "$8\${file}"
    !macroend
    !insertmacro undo "THIRD-PARTY-NOTICES.txt"
    !insertmacro undo "LICENSE"
    !insertmacro undo "Uninstall.exe"
    !insertmacro undo "omniarrow.exe"
    RMDir "$8"
    ${If} $Previous == ""
        DeleteRegKey HKCU "${ARP}"
        RMDir "$INSTDIR"
    ${EndIf}
    failed:
        !insertmacro fail "failed" 1603
    conflict:
        !insertmacro fail "conflict" 1638
SectionEnd

Section "Uninstall"
    StrCpy $Flags 0
    StrCmp $Previous "$INSTDIR" 0 invalid
    !insertmacro validateRoot
    ${If} $Passive == 0
        ClearErrors
        CopyFiles /SILENT "${EXE}" "$PLUGINSDIR\omniarrow.exe"
        IfErrors invalid
        !insertmacro ask "remove"
    ${EndIf}
    !insertmacro checkRunning
    ClearErrors
    Delete "${EXE}"
    IfErrors failed
    !insertmacro checkShortcut "Menu" "${MENU}" keep_menu
    Delete "${MENU}"
    keep_menu:
    !insertmacro checkShortcut "Desktop" "${DESK}" keep_desktop
    Delete "${DESK}"
    keep_desktop:
    ${If} $Startup == '${START}'
        DeleteRegValue HKCU "${LOGIN}" "Omni Arrow"
    ${EndIf}
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
    Delete "$INSTDIR\Uninstall.exe"
    DeleteRegKey HKCU "${ARP}"
    ; No recursive deletes. Personal profiles live in a different directory.
    RMDir "$INSTDIR"
    ${If} $Passive == 0
        !insertmacro show "removed"
    ${EndIf}
    SetErrorLevel 0
    Quit
    failed:
        !insertmacro fail "failed" 1603
    conflict:
    invalid:
        SetErrorLevel 1603
        Quit
SectionEnd
