@echo off
setlocal EnableExtensions

cd /d "%~dp0"

echo [1/6] Checking working tree...
git status --short

echo [2/6] Incrementing patch version...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0release-version.ps1"
if errorlevel 1 exit /b 1

if errorlevel 1 exit /b 1

set /p VERSION=<.release-version
del .release-version

echo Version: %VERSION%
if "%VERSION%"=="" (
    echo ERROR: Release version is empty.
    exit /b 1
)

git diff --quiet -- Cargo.toml
if not errorlevel 1 (
    echo ERROR: Cargo.toml version was not changed.
    exit /b 1
)

echo [3/6] Building release...
cargo build --release
if errorlevel 1 exit /b 1

echo [4/6] Building installer...
if not exist dist mkdir dist

set "ISCC=%LocalAppData%\Programs\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" (
    echo ERROR: Inno Setup compiler not found:
    echo %ISCC%
    exit /b 1
)

set "LUMAVIEW_VERSION=%VERSION%"
"%ISCC%" /F"lumaview-%VERSION%-setup" installer.iss
if errorlevel 1 exit /b 1

echo [5/6] Committing release version...
git add Cargo.toml Cargo.lock
git diff --cached --quiet -- Cargo.toml
if not errorlevel 1 (
    echo ERROR: No Cargo.toml changes staged for release commit.
    exit /b 1
)
git commit -m "chore: release v%VERSION%"
if errorlevel 1 (
    echo ERROR: Failed to commit release version.
    exit /b 1
)

git push origin HEAD
if errorlevel 1 (
    echo ERROR: Failed to push release commit.
    exit /b 1
)

echo [6/6] Uploading GitHub release...
where gh >nul 2>&1
if errorlevel 1 (
    echo ERROR: GitHub CLI ^(gh^) not found.
    exit /b 1
)

gh auth status >nul 2>&1
if errorlevel 1 (
    echo ERROR: GitHub CLI is not authenticated.
    echo Run: gh auth login
    exit /b 1
)

set "TAG=v%VERSION%"
git rev-parse "%TAG%" >nul 2>&1
if errorlevel 1 (
    git tag "%TAG%"
    if errorlevel 1 (
        echo ERROR: Failed to create git tag %TAG%.
        exit /b 1
    )

    git push origin "%TAG%"
    if errorlevel 1 (
        echo ERROR: Failed to push git tag %TAG%.
        exit /b 1
    )
) else (
    echo Git tag %TAG% already exists. Reusing it.
    for /f "delims=" %%A in ('git rev-list -n 1 "%TAG%"') do set "TAG_COMMIT=%%A"
    for /f "delims=" %%A in ('git rev-parse HEAD') do set "HEAD_COMMIT=%%A"
    if not "%TAG_COMMIT%"=="%HEAD_COMMIT%" (
        echo ERROR: Git tag %TAG% points to a different commit.
        echo Tag:  %TAG_COMMIT%
        echo HEAD: %HEAD_COMMIT%
        exit /b 1
    )
)

gh release view "%TAG%" >nul 2>&1
if errorlevel 1 (
    echo Creating GitHub release %TAG%...
    gh release create "%TAG%" "dist\lumaview-%VERSION%-setup.exe" --title "LumaView %VERSION%" --generate-notes
    if errorlevel 1 (
        echo ERROR: Failed to create GitHub release.
        exit /b 1
    )
) else (
    echo GitHub release %TAG% already exists. Replacing installer...
    gh release upload "%TAG%" "dist\lumaview-%VERSION%-setup.exe" --clobber
    if errorlevel 1 (
        echo ERROR: Failed to upload installer to GitHub release.
        exit /b 1
    )
)

echo.
echo Release complete:
echo GitHub: %TAG%
echo dist\lumaview-%VERSION%-setup.exe
exit /b 0
