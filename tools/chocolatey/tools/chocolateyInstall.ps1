$ErrorActionPreference = 'Stop'

$packageArgs = @{
  packageName    = $env:ChocolateyPackageName
  fileType       = 'exe'
  url64bit       = 'https://github.com/IoSonoPiero/eyecansee/releases/download/v0.78.0/EyeCanSee-0.78.0-windows-x64-setup.exe'
  checksum64     = '6bb48eadb68c3c55dd508d900f3f6876746717f3bd631d469fc70106857797be'
  checksumType64 = 'sha256'
  softwareName   = 'EyeCanSee*'
  silentArgs     = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /ALLUSERS'
  validExitCodes = @(0)
}

Install-ChocolateyPackage @packageArgs
