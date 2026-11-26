using System.Windows;
using System.IO;
using TokyoFocusLMG.Services;
using TokyoFocusLMG.ViewModels;

namespace TokyoFocusLMG;

public partial class App : Application
{
    private Mutex? _singleInstanceMutex;
    private FocusEngine? _focusEngine;
    private readonly string _logPath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "TokyoFocusLMG", "runtime.log");

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        Directory.CreateDirectory(Path.GetDirectoryName(_logPath)!);
        AppDomain.CurrentDomain.UnhandledException += (_, args) => Log("UNHANDLED " + args.ExceptionObject);
        DispatcherUnhandledException += (_, args) =>
        {
            Log("DISPATCHER " + args.Exception);
            MessageBox.Show($"东京专注轻机枪遇到一个错误：\n\n{args.Exception.Message}", "东京专注轻机枪", MessageBoxButton.OK, MessageBoxImage.Error);
            args.Handled = true;
        };
        Log("startup");

        _singleInstanceMutex = new Mutex(true, "TokyoFocusLMG.SingleInstance", out var created);
        if (!created)
        {
            MessageBox.Show("东京专注轻机枪已经在运行了。", "东京专注轻机枪", MessageBoxButton.OK, MessageBoxImage.Information);
            Shutdown();
            return;
        }

        try
        {
            var store = new StateStore();
            var state = store.Load();
            var trees = TreeCatalog.Load();
            _focusEngine = new FocusEngine(store, state);
            var viewModel = new MainViewModel(store, state, trees, _focusEngine);
            var window = new MainWindow(viewModel, _focusEngine);
            MainWindow = window;
            window.Show();
            Log("window shown");
        }
        catch (Exception ex)
        {
            Log("STARTUP FAILED " + ex);
            MessageBox.Show($"东京专注轻机枪暂时无法启动。\n\n{ex.Message}", "东京专注轻机枪", MessageBoxButton.OK, MessageBoxImage.Error);
            Shutdown(1);
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        _focusEngine?.Dispose();
        _singleInstanceMutex?.Dispose();
        base.OnExit(e);
    }

    private void Log(string message)
    {
        try
        {
            File.AppendAllText(_logPath, $"{DateTime.Now:O} {message}{Environment.NewLine}");
        }
        catch
        {
            // Logging must not interfere with shutdown.
        }
    }
}
