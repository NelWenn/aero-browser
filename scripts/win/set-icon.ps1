<#
.SYNOPSIS
    Remplace l'icône d'un exécutable Windows par celle d'un fichier .ico.
.DESCRIPTION
    AERO.exe est le programme d'amorçage de CEF, renommé : il garde l'icône de CEF tant qu'on ne
    la remplace pas. Chaque groupe d'icônes existant reçoit la nouvelle image.
#>
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Ico
)
$ErrorActionPreference = "Stop"
Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.ComponentModel; using System.IO; using System.Runtime.InteropServices;
public static class AeroIcon {
  delegate bool Names(IntPtr module, IntPtr type, IntPtr name, IntPtr data);
  delegate bool Languages(IntPtr module, IntPtr type, IntPtr name, ushort language, IntPtr data);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibraryEx(string file, IntPtr zero, uint flags);
  [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr module);
  [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern bool EnumResourceNames(IntPtr module, IntPtr type, Names each, IntPtr data);
  [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern bool EnumResourceLanguages(IntPtr module, IntPtr type, IntPtr name, Languages each, IntPtr data);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr BeginUpdateResource(string file, bool delete);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool UpdateResource(IntPtr update, IntPtr type, IntPtr name, ushort language, byte[] data, int size);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool UpdateResource(IntPtr update, IntPtr type, string name, ushort language, byte[] data, int size);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool EndUpdateResource(IntPtr update, bool discard);
  static readonly IntPtr Icon = (IntPtr)3, Group = (IntPtr)14;
  const int FirstId = 9000; // Loin des identifiants de CEF.
  static void Check(bool ok) { if (!ok) throw new Win32Exception(); }
  public static int Set(string exe, string ico) {
    var groups = new List<KeyValuePair<object, ushort>>();
    var module = LoadLibraryEx(exe, IntPtr.Zero, 2);
    Check(module != IntPtr.Zero);
    EnumResourceNames(module, Group, (m, t, name, d) => {
      object id = (long)name >> 16 == 0 ? (object)name : Marshal.PtrToStringUni(name);
      EnumResourceLanguages(m, t, name, (m2, t2, n2, language, d2) => { groups.Add(new KeyValuePair<object, ushort>(id, language)); return true; }, IntPtr.Zero);
      return true;
    }, IntPtr.Zero);
    FreeLibrary(module);
    if (groups.Count == 0) groups.Add(new KeyValuePair<object, ushort>((IntPtr)1, 0));

    var file = File.ReadAllBytes(ico);
    int count = BitConverter.ToUInt16(file, 4);
    // Même table que le fichier, où un identifiant de deux octets remplace la position.
    var table = new MemoryStream(); table.Write(file, 0, 6);
    var update = BeginUpdateResource(exe, false);
    Check(update != IntPtr.Zero);
    for (int i = 0; i < count; i++) {
      int entry = 6 + 16 * i, size = BitConverter.ToInt32(file, entry + 8), at = BitConverter.ToInt32(file, entry + 12);
      var image = new byte[size]; Array.Copy(file, at, image, 0, size);
      Check(UpdateResource(update, Icon, (IntPtr)(FirstId + i), groups[0].Value, image, size));
      table.Write(file, entry, 12); table.Write(BitConverter.GetBytes((ushort)(FirstId + i)), 0, 2);
    }
    var bytes = table.ToArray();
    foreach (var g in groups) {
      var name = g.Key as string;
      Check(name != null ? UpdateResource(update, Group, name, g.Value, bytes, bytes.Length) : UpdateResource(update, Group, (IntPtr)g.Key, g.Value, bytes, bytes.Length));
    }
    Check(EndUpdateResource(update, false));
    return groups.Count;
  }
}
"@
$n = [AeroIcon]::Set((Resolve-Path $Exe).ProviderPath, (Resolve-Path $Ico).ProviderPath)
Write-Output "Icône posée sur $(Split-Path $Exe -Leaf) ($n groupe(s))"
