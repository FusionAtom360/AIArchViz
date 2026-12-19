//! The installer's Pascal code for the pinned tools (T-519): look for each
//! tool, decide whether to copy ours, and write `tools.ini`.

use crate::package_tools::StagedTool;
use archviz_core::ToolPin;

/// `text` as an Inno Pascal string literal.
pub fn pascal_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// One Pascal function returning a pin field for a tool id.
fn accessor(name: &str, tools: &[StagedTool], field: impl Fn(&ToolPin) -> &str) -> String {
    let mut out = format!("function {name}(Id: String): String;\nbegin\n  Result := '';\n");
    for t in tools {
        out.push_str(&format!(
            "  if Id = {} then Result := {};\n",
            pascal_quote(&t.pin.id),
            pascal_quote(field(&t.pin))
        ));
    }
    out.push_str("end;\n\n");
    out
}

/// The installer's `[Code]`: look for each pinned tool, decide, and write
/// `tools.ini`. It never deletes, renames or writes anything of an existing
/// install.
pub fn iss_code(tools: &[StagedTool]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let n = tools.len();
    let mut out = format!(
        "[Code]\nvar\n  ToolPath: array[0..{last}] of String;\n  ToolHow: array[0..{last}] of String;\n  VersionRuns: Integer;\n\n",
        last = n - 1
    );
    out.push_str(&accessor("ToolEnv", tools, |p| &p.env));
    out.push_str(&accessor("ToolVersionText", tools, |p| &p.version_text));
    out.push_str(&accessor("ToolParent", tools, |p| &p.parent));
    out.push_str(&accessor("ToolFolder", tools, |p| &p.folder));
    out.push_str(&accessor("ToolGlob", tools, |p| &p.glob));
    out.push_str(&accessor("ToolExe", tools, |p| &p.exe));
    out.push_str("function ToolIndex(Id: String): Integer;\nbegin\n  Result := 0;\n");
    for (i, t) in tools.iter().enumerate() {
        out.push_str(&format!(
            "  if Id = {} then Result := {i};\n",
            pascal_quote(&t.pin.id)
        ));
    }
    out.push_str("end;\n\n");
    out.push_str(PASCAL_FIND);
    out.push_str("procedure CurStepChanged(CurStep: TSetupStep);\nbegin\n  if CurStep = ssPostInstall then begin\n");
    for t in tools {
        out.push_str(&format!(
            "    if WizardIsComponentSelected({id}) then WriteTool({id});\n",
            id = pascal_quote(&t.pin.id)
        ));
    }
    out.push_str("  end;\nend;\n");
    out
}

/// The part of the code that does not depend on the pins.
const PASCAL_FIND: &str = r#"function ParamValue(Name: String): String;
var
  I: Integer;
  P, Prefix: String;
begin
  Result := '';
  Prefix := '/' + Uppercase(Name) + '=';
  for I := 1 to ParamCount do begin
    P := ParamStr(I);
    if Pos(Prefix, Uppercase(P)) = 1 then begin
      Result := Copy(P, Length(Prefix) + 1, Length(P));
      StringChangeEx(Result, '"', '', True);
      exit;
    end;
  end;
end;

{ What the tool prints for --version, or nothing if it cannot be run. }
function VersionOf(Exe: String): String;
var
  Tmp: String;
  Text: AnsiString;
  Code: Integer;
begin
  Result := '';
  if not FileExists(Exe) then exit;
  VersionRuns := VersionRuns + 1;
  Tmp := ExpandConstant('{tmp}') + '\toolversion' + IntToStr(VersionRuns) + '.txt';
  if Exec(ExpandConstant('{cmd}'), '/C ""' + Exe + '" --version > "' + Tmp + '" 2>&1"', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    if LoadStringFromFile(Tmp, Text) then Result := String(Text);
end;

function IsPinned(Id, Exe: String): Boolean;
begin
  Result := Pos(ToolVersionText(Id), VersionOf(Exe)) > 0;
end;

{ The pinned copy that is already installed: the configured path first, then
  the default folder, then every other installed version. Empty if none. }
function FindPinned(Id: String): String;
var
  Cand, Parent: String;
  Rec: TFindRec;
begin
  Result := '';
  Cand := ParamValue(ToolEnv(Id));
  if Cand = '' then Cand := GetEnv(ToolEnv(Id));
  if (Cand <> '') and IsPinned(Id, Cand) then begin
    Result := Cand;
    exit;
  end;
  Parent := ParamValue('TOOLROOT');
  if Parent = '' then Parent := ExpandConstant('{commonpf64}');
  if ToolParent(Id) <> '' then Parent := Parent + '\' + ToolParent(Id);
  Cand := Parent + '\' + ToolFolder(Id) + '\' + ToolExe(Id);
  if IsPinned(Id, Cand) then begin
    Result := Cand;
    exit;
  end;
  if FindFirst(Parent + '\' + ToolGlob(Id), Rec) then begin
    try
      repeat
        if (Rec.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then begin
          Cand := Parent + '\' + Rec.Name + '\' + ToolExe(Id);
          if IsPinned(Id, Cand) then begin
            Result := Cand;
            exit;
          end;
        end;
      until not FindNext(Rec);
    finally
      FindClose(Rec);
    end;
  end;
end;

procedure Decide(Id: String);
var
  I: Integer;
  Found: String;
begin
  I := ToolIndex(Id);
  if ToolHow[I] <> '' then exit;
  Found := FindPinned(Id);
  if Found <> '' then begin
    ToolPath[I] := Found;
    ToolHow[I] := 'found';
  end else begin
    ToolPath[I] := ExpandConstant('{app}') + '\tools\' + Id + '\' + ToolExe(Id);
    ToolHow[I] := 'bundled';
  end;
end;

{ True when the installer must put its own copy of the tool in. }
function UseBundled(Id: String): Boolean;
begin
  Decide(Id);
  Result := ToolHow[ToolIndex(Id)] = 'bundled';
end;

procedure WriteTool(Id: String);
var
  I: Integer;
  Ini: String;
begin
  Decide(Id);
  I := ToolIndex(Id);
  Ini := ExpandConstant('{app}\tools.ini');
  SetIniString(Id, 'path', ToolPath[I], Ini);
  SetIniString(Id, 'source', ToolHow[I], Ini);
  Log('ArchViz tool ' + Id + ': ' + ToolHow[I] + ' ' + ToolPath[I]);
end;

"#;
