$ErrorActionPreference = 'Stop'

$packageArgs = @{
  packageName    = $env:ChocolateyPackageName
  fileType       = 'exe'
  url64bit       = 'https://github.com/IoSonoPiero/eyecansee/releases/download/v0.79.0/EyeCanSee-0.79.0-windows-x64-setup.exe'
  checksum64     = 'ecaa3c0d8436316c64e84f0d57276666b5a18a3700da51fd23fa2428c43a69d3'
  checksumType64 = 'sha256'
  softwareName   = 'EyeCanSee*'
  silentArgs     = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /ALLUSERS'
  validExitCodes = @(0)
}

Install-ChocolateyPackage @packageArgs
