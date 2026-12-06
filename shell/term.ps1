# Velm PowerShell integration: OSC 133 semantic prompt marks + Ctrl+G term-ai widget.
# Add to your PowerShell profile ($PROFILE):
#   . "$env:LOCALAPPDATA\velm\bin\term.ps1"

if (-not $Host.UI -or -not $Host.UI.RawUI) {
    return
}

# Preserve the user's existing prompt function while wrapping it with OSC 133 A/B/D marks.
if (-not (Get-Variable -Name _VelmOriginalPrompt -Scope Global -ErrorAction SilentlyContinue)) {
    $global:_VelmOriginalPrompt = $function:prompt
    $global:_VelmPromptInitialized = $false

    function global:prompt {
        $lastSuccess = $?
        $lastCode = if ($lastSuccess) { 0 } elseif ($null -ne $global:LASTEXITCODE -and $global:LASTEXITCODE -ne 0) { $global:LASTEXITCODE } else { 1 }
        $esc = [char]27
        $bel = [char]7

        $prefix = ""
        if ($global:_VelmPromptInitialized) {
            $prefix += "$esc]133;D;$lastCode$bel"
        } else {
            $global:_VelmPromptInitialized = $true
        }
        $prefix += "$esc]133;A$bel"

        $inner = if ($global:_VelmOriginalPrompt) {
            & $global:_VelmOriginalPrompt
        } else {
            "PS $($executionContext.SessionState.Path.CurrentLocation)$('>' * ($nestedPromptLevel + 1)) "
        }

        return "$prefix$inner$esc]133;B$bel"
    }
}

# Ctrl+G: convert natural language in the current PowerShell buffer into a shell command using local term-ai.
if (Get-Module -ListAvailable -Name PSReadLine) {
    Import-Module PSReadLine -ErrorAction SilentlyContinue

    $chord = if ($env:TERM_AI_PS_KEY) { $env:TERM_AI_PS_KEY } else { 'Ctrl+g' }

    Set-PSReadLineKeyHandler -Chord $chord -BriefDescription 'VelmTermAiSuggest' -Description 'Suggest shell command from natural language with local term-ai' -ScriptBlock {
        param($key, $arg)

        $line = $null
        $cursor = $null
        [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
        if ([string]::IsNullOrWhiteSpace($line)) {
            return
        }

        $termAiCmd = Get-Command term-ai -ErrorAction SilentlyContinue
        $termAiPath = if ($termAiCmd) {
            $termAiCmd.Source
        } elseif ($PSScriptRoot) {
            $bundled = Join-Path $PSScriptRoot 'term-ai.exe'
            if (Test-Path $bundled) { $bundled } else { $null }
        } else {
            $null
        }
        if (-not $termAiPath) {
            [Microsoft.PowerShell.PSConsoleReadLine]::AddToHistory("# term-ai not found on PATH")
            return
        }

        $cwd = (Get-Location).Path
        $cliArgs = @('suggest', '--cwd', $cwd)

        $gitCmd = Get-Command git -ErrorAction SilentlyContinue
        if ($gitCmd) {
            try {
                $branch = (& git symbolic-ref --quiet --short HEAD 2>$null)
                if (-not $branch) {
                    $branch = (& git rev-parse --short HEAD 2>$null)
                }
                if ($branch) {
                    $cliArgs += @('--branch', ($branch | Select-Object -First 1).Trim())
                }
            } catch {
                # Ignore git errors outside repositories.
            }
        }

        $cliArgs += @('--', $line)

        try {
            $out = (& $termAiPath @cliArgs 2>$null)
            $rc = $LASTEXITCODE
            $suggestion = ($out -join "`n").Trim()

            if (($rc -eq 0 -or $rc -eq 4) -and -not [string]::IsNullOrWhiteSpace($suggestion)) {
                [Microsoft.PowerShell.PSConsoleReadLine]::Replace(0, $line.Length, $suggestion)
                [Microsoft.PowerShell.PSConsoleReadLine]::EndOfLine()
            }
        } catch {
            # Keep the user's original buffer intact if term-ai fails.
        }
    }
}
