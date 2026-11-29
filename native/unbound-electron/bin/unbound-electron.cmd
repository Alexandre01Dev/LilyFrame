@echo off
rem unbound-electron <app folder | main script> [arguments...]
rem
rem Windows's launcher (bin/unbound-electron is the POSIX one, and says the same): starts unbound-electron.js, beside
rem this script, in a Node 22.15 or later. UNBOUND_ELECTRON_NODE first (a Node's path, or "bundled" for the package's
rem own), else the node on PATH when it is recent enough, else the package's own native\win-<arch>\node.exe.
setlocal EnableExtensions EnableDelayedExpansion
set "HERE=%~dp0"
set "ARCH=x64"
if /i "%PROCESSOR_ARCHITECTURE%"=="ARM64" set "ARCH=arm64"
if /i "%PROCESSOR_ARCHITECTURE%"=="x86" if not defined PROCESSOR_ARCHITEW6432 set "ARCH=x86"
set "BUNDLED=%HERE%..\native\win-%ARCH%\node.exe"
set "NODE="

if /i "%UNBOUND_ELECTRON_NODE%"=="bundled" goto bundled
if defined UNBOUND_ELECTRON_NODE (
  set "CANDIDATE=%UNBOUND_ELECTRON_NODE%"
  call :recent
  if not defined NODE (
    echo unbound-electron: UNBOUND_ELECTRON_NODE=%UNBOUND_ELECTRON_NODE% is no Node 22.15 or later 1>&2
    exit /b 1
  )
  goto run
)

set "CANDIDATE="
for /f "delims=" %%p in ('where node 2^>nul') do if not defined CANDIDATE set "CANDIDATE=%%p"
if defined CANDIDATE call :recent
if defined NODE goto run

:bundled
if exist "%BUNDLED%" (
  set "NODE=%BUNDLED%"
  goto run
)
echo unbound-electron needs Node 22.15 or later: none suitable on PATH, and this package has no Node of its own for win-%ARCH% 1>&2
exit /b 1

:run
if "%UNBOUND_ELECTRON_TRACE_NODE%"=="1" echo unbound-electron: Node from !NODE! 1>&2
"%NODE%" "%HERE%unbound-electron.js" %*
exit /b %ERRORLEVEL%

rem Sets NODE to CANDIDATE when it can run unbound-electron: a Node with module.registerHooks (22.15 or later; 23.0 to 23.4
rem lack it). Asked of Node itself, which spares parsing its version in cmd.
:recent
"%CANDIDATE%" -e "process.exit(typeof require('node:module').registerHooks === 'function' ? 0 : 1)" >nul 2>nul && set "NODE=%CANDIDATE%"
exit /b 0
