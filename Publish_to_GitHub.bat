@echo off
setlocal
cd /d "%~dp0"
title Publish IntentCraft to GitHub

echo ==============================================
echo   Publish IntentCraft to GitHub
 echo ==============================================
echo.
echo This will use the repository identity:
echo   Name:  Gareth
echo   Email: gtrogers2011@gmail.com
echo   Repo:  https://github.com/gtrogers2011/IntentCraft.git
echo.
echo Make sure you have already created that empty repository on GitHub
 echo and have permission to push to the ArtCraft organization.
echo.
pause

where git >nul 2>&1
if errorlevel 1 (
  echo ERROR: Git was not found. Install Git for Windows, then run this file again.
  goto failed
)

git rev-parse --is-inside-work-tree >nul 2>&1
if errorlevel 1 (
  echo Initializing Git repository...
  git init
  if errorlevel 1 goto failed
)

git config user.name "Gareth"
if errorlevel 1 goto failed
git config user.email "gtrogers2011@gmail.com"
if errorlevel 1 goto failed

echo.
echo Staging project files...
git add -A
if errorlevel 1 goto failed

git diff --cached --quiet
if errorlevel 2 goto failed
if not errorlevel 1 goto no_changes

echo Creating initial commit...
git commit -m "Initial IntentCraft MVP"
if errorlevel 1 goto failed

goto configure_remote

:no_changes
echo No new staged changes; using the existing commit.

:configure_remote
echo.
echo Setting the GitHub remote...
git remote get-url origin >nul 2>&1
if errorlevel 1 (
  git remote add origin https://github.com/gtrogers2011/IntentCraft.git
) else (
  git remote set-url origin https://github.com/gtrogers2011/IntentCraft.git
)
if errorlevel 1 goto failed

echo.
echo Pushing main to GitHub. Git may ask you to sign in in a browser.
git branch -M main
if errorlevel 1 goto failed
git push -u origin main
if errorlevel 1 goto failed

echo.
echo SUCCESS: IntentCraft has been pushed to:
echo https://github.com/storytold/intentcraft
pause
exit /b 0

:failed
echo.
echo The publish step did not complete. Read the error above.
echo Common causes: the GitHub repo has not been created, you lack permission,
echo or Git needs you to sign in. No force-push was performed.
pause
exit /b 1
