"""The shared finder's Windows starter (agent_lookup 1.1.0, copied from FormVis), run on any system: every test passes platform "win32" and a
made-up environment, and the shims are plain files in a temporary folder, so nothing is started."""

import pytest

from app.agent import agent_lookup

CMD = {"COMSPEC": "C:\\Windows\\cmd.exe"}
TYPED = 'Remove the "red car & del /q *.png'
NPM_SHIM = ('@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\n'
            'IF EXIST "%dp0%\\node.exe" (\r\n  SET "_prog=%dp0%\\node.exe"\r\n) ELSE (\r\n  SET "_prog=node"\r\n'
            '  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  '
            '"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js" %*\r\n')
PNPM_SHIM = ('@SETLOCAL\r\n@IF NOT DEFINED NODE_PATH (\r\n  @SET "NODE_PATH=C:\\pnpm\\global\\5\\node_modules"\r\n) ELSE (\r\n'
             '  @SET "NODE_PATH=%NODE_PATH%;C:\\pnpm\\global\\5\\node_modules"\r\n)\r\n@IF EXIST "%~dp0\\node.exe" (\r\n'
             '  "%~dp0\\node.exe"  "%~dp0\\global\\5\\node_modules\\@anthropic-ai\\claude-code\\cli.js" %*\r\n) ELSE (\r\n'
             '  @SET PATHEXT=%PATHEXT:;.JS;=;%\r\n  node  "%~dp0\\global\\5\\node_modules\\@anthropic-ai\\claude-code\\cli.js" %*\r\n)\r\n')
BUN_SHIM = '@"%~dp0\\bun.exe" "%~dp0\\install\\global\\node_modules\\tool\\cli.js" %*\r\n'


def _file(path, text=""):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return path


def _no_which(monkeypatch):
    monkeypatch.setattr(agent_lookup.shutil, "which", lambda name, path=None: None)


@pytest.mark.parametrize("name", ["codex.cmd", "codex.CMD", "codex.Cmd", "codex.cmd.", "codex.cmd ", "codex.cmd. .", "codex.bat"])
def test_an_npm_shim_in_any_letter_case_or_with_trailing_dots_or_spaces_starts_node_and_its_script(tmp_path, name):
    shim = _file(tmp_path / name, NPM_SHIM)
    script = _file(tmp_path / "node_modules" / "@openai" / "codex" / "bin" / "codex.js")
    node = _file(tmp_path / "node.exe")
    assert agent_lookup.start_argv([str(shim), "--", TYPED], CMD, "win32") == [str(node), str(script), "--", TYPED]


def test_a_pnpm_shim_that_sets_node_path_starts_node_and_its_script(tmp_path, monkeypatch):
    shim = _file(tmp_path / "claude.CMD", PNPM_SHIM)
    script = _file(tmp_path / "global" / "5" / "node_modules" / "@anthropic-ai" / "claude-code" / "cli.js")
    elsewhere = str(tmp_path / "nodejs" / "node.exe")
    monkeypatch.setattr(agent_lookup.shutil, "which", lambda name, path=None: elsewhere if name == "node" else None)
    assert agent_lookup.start_argv([str(shim), TYPED], CMD, "win32") == [elsewhere, str(script), TYPED]
    node = _file(tmp_path / "node.exe")
    assert agent_lookup.start_argv([str(shim), TYPED], CMD, "win32") == [str(node), str(script), TYPED]


def test_a_bun_shim_starts_bun_and_its_script(tmp_path, monkeypatch):
    shim = _file(tmp_path / "tool.cmd", BUN_SHIM)
    script = _file(tmp_path / "install" / "global" / "node_modules" / "tool" / "cli.js")
    bun = _file(tmp_path / "bun.exe")
    assert agent_lookup.start_argv([str(shim), "a b"], CMD, "win32") == [str(bun), str(script), "a b"]
    shim.write_text('@bun "%~dp0\\install\\global\\node_modules\\tool\\cli.js" %*\r\n')
    bun.unlink()
    monkeypatch.setattr(agent_lookup.shutil, "which", lambda name, path=None: "C:\\bun\\bun.exe" if name == "bun" else None)
    assert agent_lookup.start_argv([str(shim), TYPED], CMD, "win32") == ["C:\\bun\\bun.exe", str(script), TYPED]


def test_a_shim_to_an_exe_starts_the_exe(tmp_path):
    shim = _file(tmp_path / "tool.cmd", '@"%~dp0\\vendor\\tool.exe" %*\r\n')
    exe = _file(tmp_path / "vendor" / "tool.exe")
    assert agent_lookup.start_argv([str(shim), TYPED], CMD, "win32") == [str(exe), TYPED]


def test_a_shim_whose_lines_name_different_runners_is_not_followed(tmp_path, monkeypatch):
    _no_which(monkeypatch)
    shim = _file(tmp_path / "tool.cmd", '"%~dp0\\node.exe" "%~dp0\\cli.js" %*\r\nbun "%~dp0\\cli.js" %*\r\n')
    _file(tmp_path / "cli.js")
    _file(tmp_path / "node.exe")
    assert agent_lookup.shim_target(str(shim), {}) is None
    shim.write_text('SET "_prog=%dp0%\\python.exe"\r\n"%_prog%" "%dp0%\\cli.js" %*\r\n')
    assert agent_lookup.shim_target(str(shim), {}) is None


def test_a_shim_with_a_missing_target_or_runner_falls_back_to_the_checked_command_interpreter(tmp_path, monkeypatch):
    _no_which(monkeypatch)
    shim = _file(tmp_path / "codex.cmd", NPM_SHIM)
    assert agent_lookup.shim_target(str(shim), {}) is None
    _file(tmp_path / "node_modules" / "@openai" / "codex" / "bin" / "codex.js")
    assert agent_lookup.shim_target(str(shim), {}) is None
    assert agent_lookup.start_argv([str(shim), "--version"], CMD, "win32") == ["C:\\Windows\\cmd.exe", "/c", str(shim), "--version"]
    with pytest.raises(agent_lookup.CommandLineRefused, match="standard input or a file"):
        agent_lookup.start_argv([str(shim), TYPED], CMD, "win32")


def test_a_launcher_that_sets_its_own_variables_is_not_read_as_a_shim(tmp_path):
    shim = _file(tmp_path / "bin" / "agy.cmd", '@echo off\r\nset ELECTRON_RUN_AS_NODE=1\r\n"%~dp0..\\App.exe" %*\r\n')
    _file(tmp_path / "App.exe")
    assert agent_lookup.shim_target(str(shim), {}) is None


@pytest.mark.parametrize("char", list('&|<>^()!%"') + ["\n", "\r", "\t", "\x00", "\x1b", "\x7f"])
def test_through_the_command_interpreter_every_refused_character_is_refused_in_a_word(char):
    with pytest.raises(agent_lookup.CommandLineRefused, match="standard input or a file"):
        agent_lookup.start_argv(["C:\\npm\\tool.cmd", "--", f"a{char}b"], CMD, "win32")


@pytest.mark.parametrize("char", list('&|<>^()!%"') + ["\x01"])
def test_through_the_command_interpreter_the_program_path_is_held_to_the_same_rule(char):
    with pytest.raises(agent_lookup.CommandLineRefused, match="path of this program"):
        agent_lookup.start_argv([f"C:\\to{char}ol\\tool.cmd", "--version"], CMD, "win32")


def test_a_quoted_program_path_may_not_be_followed_by_a_quoted_word_or_hold_an_at_sign():
    spaced = "C:\\Users\\A B\\npm\\tool.cmd"
    assert agent_lookup.start_argv([spaced, "--version"], CMD, "win32") == ["C:\\Windows\\cmd.exe", "/c", spaced, "--version"]
    for words in ([spaced, "two words"], [spaced, ""], [spaced, "tab\there"], ["C:\\Users\\a@b c\\tool.cmd"]):
        with pytest.raises(agent_lookup.CommandLineRefused):
            agent_lookup.start_argv(words, CMD, "win32")
    assert agent_lookup.start_argv(["C:\\npm\\tool.cmd", "two words", ""], CMD, "win32")[-2:] == ["two words", ""]


@pytest.mark.parametrize("word", ["plain", "two words", "--flag=value", "C:\\Users\\A B\\file.txt", "a,b;c", "it's fine", "user@host"])
def test_plain_words_still_go_through_the_command_interpreter(word):
    assert agent_lookup.start_argv(["C:\\npm\\tool.cmd", word], CMD, "win32") == ["C:\\Windows\\cmd.exe", "/c", "C:\\npm\\tool.cmd", word]


def test_a_program_that_is_not_a_batch_file_starts_directly_with_any_words():
    for program in ("C:\\bin\\claude.exe", "C:\\bin\\claude", "C:\\bin\\claude.cmdx"):
        assert agent_lookup.start_argv([program, TYPED], CMD, "win32") == [program, TYPED]


@pytest.mark.parametrize("name, batch", [("a.cmd", True), ("a.BAT", True), ("a.cmd. ", True), ("a.cmd::$DATA", True),
                                         ("a.exe", False), ("a.cmd.exe", False), ("cmd", False)])
def test_batch_file_reads_the_name_as_windows_opens_it(name, batch):
    assert agent_lookup.batch_file("C:\\x\\" + name) is batch


def test_the_refusal_is_an_os_error_so_a_check_reports_it_as_not_starting(tmp_path):
    found = agent_lookup.Found("codex", "Codex", path="C:\\a&b\\codex.cmd", state="found")
    agent_lookup.forget()
    assert agent_lookup.check(found, env=CMD, platform="win32").state == "broken"
    assert "standard input or a file" in found.error


def test_a_chat_prompt_with_context_reaches_an_npm_shim_script_unchanged(tmp_path):
    shim = _file(tmp_path / "claude.cmd", NPM_SHIM)
    script = _file(tmp_path / "node_modules" / "@openai" / "codex" / "bin" / "codex.js")
    node = _file(tmp_path / "node.exe")
    prompt = 'Fix the title\n\n[context: composition "a" & b %PATH%]'
    argv = agent_lookup.start_argv([str(shim), "-p", prompt, "--verbose"], {"PATH": ""}, "win32")
    assert argv == [str(node), str(script), "-p", prompt, "--verbose"]


def test_a_program_in_a_folder_with_brackets_is_refused_through_the_command_interpreter(tmp_path):
    batch = _file(tmp_path / "Program Files (x86)" / "agent.bat", "@echo off\r\n")
    with pytest.raises(agent_lookup.CommandLineRefused, match="path of this program"):
        agent_lookup.start_argv([str(batch), "--version"], CMD, "win32")


def test_the_tab_and_chat_commands_go_through_the_shared_starter(monkeypatch):
    from app.agent import claude_code

    monkeypatch.setattr(claude_code, "usable", lambda kind: "C:\\npm\\claude.cmd")
    monkeypatch.setattr(claude_code.agent_lookup, "start_argv", lambda cmd: ["started", *cmd])
    tab = claude_code.argv("mcp.json", prompt="a & b")
    chat = claude_code.headless("mcp.json")
    assert tab[:2] == chat[:2] == ["started", "C:\\npm\\claude.cmd"]
    assert "a & b" in tab and chat[2] == "-p" and chat[3].startswith("--")
