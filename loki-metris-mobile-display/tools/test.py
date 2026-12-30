#!/usr/bin/env python3
"""Run current project tests with the existing Rust, NSH and platform toolchains."""
# 引入参数解析、环境变量、路径、进程等标准库
import argparse
import os
from pathlib import Path
import platform
import shlex
import shutil
import subprocess
import sys
import tempfile

# 仓库根目录
ROOT = Path(__file__).resolve().parents[1]


# 将原样测试二进制移到临时目录，避免 macOS 安全框架遍历庞大的 Cargo 输出目录。
def run_rust_binary(arguments):
    if not arguments:
        raise SystemExit('Missing Rust test executable')
    source = Path(arguments[0]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='loki-rust-test-') as directory:
        executable = Path(directory) / source.name
        shutil.copy2(source, executable)
        return subprocess.run([str(executable), *arguments[1:]], cwd=ROOT).returncode


# 返回指定测试套件要依次执行的命令
def commands(suite, output):
    # 用当前解释器运行 Python 脚本
    python = sys.executable
    # 默认套件：格式、静态检查、Rust 测试、打包测试、凭据测试与 NSH 界面回归
    if suite == 'unit':
        result = [
            # 格式检查
            ['cargo', 'fmt', '--all', '--check'],
            # 静态检查，警告视为错误
            ['cargo', 'clippy', '--workspace', '--all-targets', '--all-features', '--locked', '--', '-D', 'warnings'],
            # Rust 测试
            ['cargo', 'test', '--workspace', '--all-targets', '--locked'],
            # 打包相关的 Python 测试
            [python, '-m', 'unittest', 'discover', '-s', 'src/tests/packaging', '-p', 'test_*.py'],
        ]
        # 类 Unix 上增加 Linux 凭据的测试
        if os.name == 'posix':
            result.append([python, 'src/native/credentials/test_linux.py'])
        # macOS 上增加小组件宿主测试
        if sys.platform == 'darwin':
            result.append([python, 'platform/ios/Tests/run_tests.py', '--output', str(output / 'widget-host')])
        # NSH 类型检查
        result.append(['nsh', 'check'])
        # 依次运行 NSH 界面与播放生命周期回归，并输出 JUnit 报告
        for name in ['app.test.tsx', 'app-recovery.test.tsx', 'mobile-app.test.tsx', 'image-playback.test.ts']:
            result.append(['nsh', 'test', 'src/tests/desktop/' + name, '--junit',
                           str(output / (name + '.xml'))])
        return result
    # Android 入口与小组件渲染测试
    if suite == 'android':
        return [[python, 'src/tests/android/test_entry.py'],
                [python, 'src/tests/android/test_widget.py']]
    # 手表缓存测试
    if suite == 'watch':
        return [[python, 'platform/watchos/Tests/run_tests.py', '--report', str(output / 'cache.json')]]
    # iOS 小组件测试
    if suite == 'ios':
        return [[python, 'platform/ios/Tests/run_tests.py', '--output', str(output)]]
    if suite == 'simulator':
        return [['nsh', 'test', 'src/tests/desktop/mobile-native.test.tsx', '--target', 'ios',
                 '--junit', str(output / 'results.xml')]]
    # 像素级视觉测试
    if suite == 'visual':
        return [[python, 'src/tests/visual/run.py', '--suite', 'all', '--output', str(output)]]
    # 其余为真实协议的联调测试
    return [[python, 'src/tests/integration/run.py', '--output', str(output)]]


# 入口：解析参数、准备输出目录并逐条执行命令
def main():
    # 测试与打包脚本需要 Python 3.11+，版本过低时给出明确提示而不是导入错误
    if sys.version_info < (3, 11):
        raise SystemExit(f'Python 3.11+ is required, found {sys.version.split()[0]}')
    parser = argparse.ArgumentParser(description=__doc__)
    # 选择套件
    parser.add_argument('--suite', choices=['unit', 'android', 'ios', 'simulator', 'watch', 'visual', 'integration'], default='unit')
    # 结果根目录，按套件分子目录
    parser.add_argument('--output', type=Path, default=ROOT / 'output/tests', help='Results root, grouped by suite')
    args = parser.parse_args()
    # 这些套件依赖 macOS 与 Xcode 工具
    if args.suite in {'ios', 'simulator', 'watch', 'visual', 'integration'} and sys.platform != 'darwin':
        parser.error('This suite requires the existing macOS/Xcode tools')
    output = args.output.expanduser().resolve() / args.suite
    output.mkdir(parents=True, exist_ok=True)
    environment = os.environ.copy()
    # 避免生成 .pyc 文件
    environment['PYTHONDONTWRITEBYTECODE'] = '1'
    if sys.platform == 'darwin':
        # 保留调用者显式设置的 runner；只为本机测试提供等字节的启动隔离。
        architecture = 'AARCH64' if platform.machine() == 'arm64' else 'X86_64'
        runner_key = f'CARGO_TARGET_{architecture}_APPLE_DARWIN_RUNNER'
        environment.setdefault(runner_key, shlex.join([sys.executable, str(Path(__file__).resolve()),
                                                      '--rust-runner']))
    if args.suite == 'simulator':
        sys.path.insert(0, str(ROOT / 'tools/build'))
        from widget_support import prepare_simulator
        prepare_simulator(ROOT, environment)
        (ROOT / 'output/tests/nsh-0.11.1/ios').mkdir(parents=True, exist_ok=True)
    # 逐条执行，失败立即停止
    for command in commands(args.suite, output):
        # 先打印命令便于排查
        print('+ ' + shlex.join(command), flush=True)
        subprocess.run(command, cwd=ROOT, env=environment, check=True)


# 脚本入口
if __name__ == '__main__':
    try:
        if sys.argv[1:2] == ['--rust-runner']:
            raise SystemExit(run_rust_binary(sys.argv[2:]))
        main()
    # 子命令失败时沿用其退出码，且不输出多余的堆栈
    except subprocess.CalledProcessError as error:
        raise SystemExit(error.returncode) from None
