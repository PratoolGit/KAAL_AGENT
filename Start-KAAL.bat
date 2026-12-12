@echo off
setlocal
cd /d "%~dp0"
title KAAL — Personal Intelligence
where node >nul 2>nul
if errorlevel 1 (
  echo Node.js 22.12 or newer is required.
  echo Install Node.js from https://nodejs.org/ and run this launcher again.
  pause
  exit /b 1
)
npm run quickstart
if errorlevel 1 (
  echo.
  echo KAAL did not start successfully. Review the message above.
  pause
)
