@echo off
setlocal
rem x64 MSVC prompt: run.cmd <finished Windows SDK> <launcher build folder containing catalog.h>
if "%~2"=="" exit /b 64
set "sdk=%~f1"
set "catalog=%~f2"
pushd "%~dp0" || exit /b 1
set "TEMP=%CD%"
set "TMP=%CD%"
cl /nologo /std:c++17 /EHsc /utf-8 /O1 /W4 /MT /I"%catalog%" /I"..\shared-host" offline.cpp /link /INCREMENTAL:NO bcrypt.lib shlwapi.lib comdlg32.lib
if not errorlevel 1 offline.exe "%sdk%"
set "rc=%errorlevel%"
popd
exit /b %rc%
