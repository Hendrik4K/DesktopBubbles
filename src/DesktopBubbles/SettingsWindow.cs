using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using DesktopBubbles.Core;

namespace DesktopBubbles;

internal enum AppearanceScope { App, Bubbles, Window }

internal sealed class SettingsWindow : Window
{
    private readonly App app;
    private readonly Border surface, preview = new() { Name = "AppearancePreview" };
    private readonly StackPanel groups = new();
    private readonly TranslateTransform pillShift = new();
    private readonly Border selectionPill;
    private double? pillY;
    private readonly ContentControl pane = new();
    private readonly Button settingsButton, closeButton, createButton;
    private readonly Dictionary<Guid, Border> thumbnails = [];
    private Border? swatch;
    private Border? modeSwatch;
    private ContentControl? modeAction;
    private Button? modeApplyButton;
    private ComboBox? themeSelector;
    private bool editingModeColor, editingDarkMode;
    internal Button? ModeColorButton { get; private set; }
    internal Button? LanguageSwitch { get; private set; }
    private Canvas? folderCanvas;
    private Grid? folderStage;
    private ScrollViewer? folderViewport;
    private TextBlock? previewDimensions;
    private double previewScale = 1d / 3;
    private UIElement? standardDetails;
    private ContentControl? colorOverlay;
    internal Button? ColorButton { get; private set; }
    internal Button? PreviewScaleButton { get; private set; }
    internal CheckBox? LinkColorsCheckBox { get; private set; }
    internal ComboBox? GlassSelector { get; private set; }
    internal Button? FrostedFoldersButton { get; private set; }
    internal Border AppearancePreview => preview;
    internal PixelRect PreviewFootprint => AppearanceGeometry.Folder(app.State.Settings, selected?.Items.Count ?? 0);
    private BubbleGroup? selected;
    private AppearanceScope lastTabScope = AppearanceScope.Bubbles;
    internal AppearanceScope Scope { get; private set; } = AppearanceScope.Bubbles;
    internal Slider? TransparencySlider { get; private set; }
    internal Slider? SizeSlider { get; private set; }
    internal Slider? RoundingSlider { get; private set; }
    internal Slider? LiquidStrengthSlider { get; private set; }
    internal CheckBox? AutoCloseCheckBox { get; private set; }
    internal CheckBox? CollectDuplicatesCheckBox { get; private set; }
    internal TextBlock? AutoCloseSeconds { get; private set; }
    internal FrameworkElement? AutoCloseStepper { get; private set; }
    internal Button? ResetColorsButton { get; private set; }
    internal TextBlock? TransparencyValue { get; private set; }
    internal LiveMeasurementBar Measurement { get; }
    internal DividerScroll Divider { get; } = new();
    // The gear swells on hover; it turns 135° to the left and lights up while the settings are open,
    // turning back to the right when they close, over the whole page hand-over.
    private readonly ScaleTransform gearScale = new(1, 1);
    private readonly RotateTransform gearTurn = new(0);
    private readonly SolidColorBrush gearInk = new(Colors.Black);
    private static readonly Color GearLit = Color.FromRgb(0xF2, 0xB1, 0x1B);
    private void GearSwell(double factor)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut }; var time = TimeSpan.FromSeconds(factor > 1 ? .18 : .26);
        gearScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(factor, time) { EasingFunction = ease });
        gearScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(factor, time) { EasingFunction = ease });
    }
    private void SetGear(bool open)
    {
        double angle = open ? -135 : 0; var ink = open ? GearLit : ((SolidColorBrush)Ui.Resource("Ink")).Color;
        if (!IsLoaded || !SettingsMotion.Enabled(app))
        { gearTurn.BeginAnimation(RotateTransform.AngleProperty, null); gearTurn.Angle = angle; gearInk.BeginAnimation(SolidColorBrush.ColorProperty, null); gearInk.Color = ink; return; }
        if (Math.Abs(gearTurn.Angle - angle) < .1 && gearInk.Color == ink) return;
        // Turns, overshoots a touch and settles into place like a detent.
        gearTurn.BeginAnimation(RotateTransform.AngleProperty, new DoubleAnimation(angle, TimeSpan.FromSeconds(SettingsMotion.PageOut + SettingsMotion.PageIn + .08)) { EasingFunction = new BackEase { Amplitude = .3, EasingMode = EasingMode.EaseInOut } });
        gearInk.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(ink, TimeSpan.FromMilliseconds(320)));
    }
    internal ColorPickerPanel? Picker { get; private set; }
    public SettingsWindow(App app)
    {
        this.app = app; Title = "DesktopBubbles";
        selectionPill = new Border { CornerRadius = new CornerRadius(12), VerticalAlignment = VerticalAlignment.Top, RenderTransform = pillShift, Visibility = Visibility.Hidden, IsHitTestVisible = false };
        selectionPill.SetResourceReference(Border.BackgroundProperty, "HoverFill");
        MinWidth = 600; MinHeight = 510;
        MaxWidth = SystemParameters.WorkArea.Width; MaxHeight = SystemParameters.WorkArea.Height;
        // Default: tall enough for the whole folder preview at 1:3. A size the user chose is kept
        // until the next app version.
        var stored = app.State.Settings;
        bool keep = stored.SettingsWindowVersion == AppVersion && stored.SettingsWindowWidth is > 0 && stored.SettingsWindowHeight is > 0;
        Width = Math.Clamp(keep ? stored.SettingsWindowWidth!.Value : 660, MinWidth, MaxWidth);
        Height = Math.Clamp(keep ? stored.SettingsWindowHeight!.Value : 760, MinHeight, MaxHeight);
        // Reopens where it was closed, as long as that spot is still on a screen.
        double screenLeft = SystemParameters.VirtualScreenLeft, screenTop = SystemParameters.VirtualScreenTop;
        if (stored.SettingsWindowLeft is double left && stored.SettingsWindowTop is double top && double.IsFinite(left) && double.IsFinite(top)
            && left > screenLeft - Width + 120 && left < screenLeft + SystemParameters.VirtualScreenWidth - 120
            && top >= screenTop - 8 && top < screenTop + SystemParameters.VirtualScreenHeight - 80)
        { WindowStartupLocation = WindowStartupLocation.Manual; Left = left; Top = top; }
        else WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Ui.Chrome(this, true);
        var layout = new Grid(); layout.RowDefinitions.Add(new RowDefinition { Height = new GridLength(44) });
        layout.RowDefinitions.Add(new RowDefinition()); layout.RowDefinitions.Add(new RowDefinition { Height = new GridLength(86) });
        surface = new Border { CornerRadius = new CornerRadius(Ui.AppRadius), BorderBrush = Ui.GlassRim(), BorderThickness = new Thickness(1), Child = layout }; Content = surface;
        var titlebar = new DockPanel { Margin = new Thickness(18, 5, 8, 5), LastChildFill = true };
        var close = closeButton = Ui.IconButton("\uE8BB", "", Close); close.BorderThickness = new Thickness(0); DockPanel.SetDock(close, Dock.Right); titlebar.Children.Add(close);
        var brand = new StackPanel { Orientation = Orientation.Horizontal, Background = Brushes.Transparent, VerticalAlignment = VerticalAlignment.Center };
        brand.Children.Add(Logo()); brand.Children.Add(Ui.Text("DesktopBubbles", 14)); titlebar.Children.Add(brand);
        brand.MouseLeftButtonDown += (_, e) => { if (e.LeftButton == MouseButtonState.Pressed) try { DragMove(); } catch (InvalidOperationException) { } };
        layout.Children.Add(titlebar);
        var body = new Grid(); Grid.SetRow(body, 1); Grid.SetRowSpan(body, 2); body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(176) }); body.ColumnDefinitions.Add(new ColumnDefinition()); layout.Children.Add(body);
        // The list reaches down to just above "Neu" and fades out there instead of passing behind it.
        var rail = new Border { Padding = new Thickness(12, 14, 10, 0), Margin = new Thickness(0, 0, 0, 72) };
        // Selection pill beneath the rows; it glides to the last clicked group and stays there.
        var railContent = new Grid(); railContent.Children.Add(selectionPill); railContent.Children.Add(groups);
        var railScroll = new ScrollViewer { Content = railContent, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        Divider.Track(railScroll); SettingsMotion.EdgeFade(railScroll); SettingsMotion.SmoothWheel(railScroll);
        rail.Child = railScroll; body.Children.Add(rail);
        pane.Margin = new Thickness(28, 18, 26, 100); Grid.SetColumn(pane, 1); body.Children.Add(pane);
        var bottom = new Grid(); Grid.SetRow(bottom, 2); bottom.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(176) }); bottom.ColumnDefinitions.Add(new ColumnDefinition()); bottom.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(52) });
        layout.Children.Add(bottom);
        // The line ends level with the bottom of "Neu".
        Divider.Margin = new Thickness(176 - 7.5, 0, 0, 18); Grid.SetRow(Divider, 1); Grid.SetRowSpan(Divider, 2); Panel.SetZIndex(Divider, 2); layout.Children.Add(Divider);
        var create = createButton = Ui.Button("", app.CreateGroup); create.Style = (Style)FindResource("DashedButton"); create.Margin = new Thickness(20, 18, 20, 18); bottom.Children.Add(create);
        // The dashes slowly run around "Neu". A light timer, not an endless animation: a forever
        // animation keeps WPF's clock running, which delays layout to its ticks and can throttle every
        // other animation in the window. It only runs while the window is on screen.
        var drift = new System.Windows.Threading.DispatcherTimer(System.Windows.Threading.DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(50) };
        var driftClock = Stopwatch.StartNew(); System.Windows.Shapes.Shape? dashes = null;
        drift.Tick += (_, _) => { if (dashes is not null) dashes.StrokeDashOffset = -(driftClock.Elapsed.TotalSeconds / 1.6 * 7 % 7); };
        void Drift() { bool run = dashes is not null && IsVisible && WindowState != WindowState.Minimized && SettingsMotion.Enabled(app); if (run) drift.Start(); else drift.Stop(); }
        create.Loaded += (_, _) => { dashes = create.Template?.FindName("Dashes", create) as System.Windows.Shapes.Shape; Drift(); };
        IsVisibleChanged += (_, _) => Drift(); StateChanged += (_, _) => Drift(); Closed += (_, _) => drift.Stop();
        Measurement = new LiveMeasurementBar(this, () => SettingsMotion.Enabled(app)); Grid.SetColumn(Measurement, 1); bottom.Children.Add(Measurement);
        settingsButton = Ui.IconButton("\uE713", "", () => SelectScope(Scope == AppearanceScope.App ? AppearanceScope.Bubbles : AppearanceScope.App));
        // Drawn as a shape with room around it: it turns and swells crisply and is never cut off.
        var gear = Ui.GlyphPath("", 20); gear.Fill = gearInk;
        gear.RenderTransformOrigin = new Point(.5, .5); gear.RenderTransform = new TransformGroup { Children = { gearScale, gearTurn } };
        settingsButton.Style = (Style)FindResource("PlainButton"); settingsButton.Padding = new Thickness(0); settingsButton.Content = gear;
        settingsButton.HorizontalContentAlignment = HorizontalAlignment.Center; settingsButton.VerticalContentAlignment = VerticalAlignment.Center;
        settingsButton.MouseEnter += (_, _) => GearSwell(1.2); settingsButton.MouseLeave += (_, _) => GearSwell(1);
        settingsButton.Width = settingsButton.Height = 36; ApplyChromeTexts();
        settingsButton.VerticalAlignment = VerticalAlignment.Center; settingsButton.Margin = new Thickness(0, 0, 12, 0);
        Grid.SetColumn(settingsButton, 2); bottom.Children.Add(settingsButton);
        SourceInitialized += (_, _) => Ui.Backdrop(this, app.State.Settings);
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key == Key.Escape) { if (Picker is not null) CancelColorEdit(); else Close(); e.Handled = true; }
            if (e.Key == Key.N && Keyboard.Modifiers.HasFlag(ModifierKeys.Control)) { app.CreateGroup(); e.Handled = true; }
        };
        glide = new WindowGlide(this);
        Closing += (_, e) =>
        {
            if (e.Cancel) return;
            // Room made for 1:1 or the colour picker is temporary; remember the size from before it
            // (or the size a glide back is heading for).
            var settings = app.State.Settings; double scale = VisualTreeHelper.GetDpi(this).DpiScaleX;
            PixelRect? basis = restBounds ?? (glide.Running ? glide.Target : null);
            settings.SettingsWindowWidth = basis is { } wide ? wide.Width / scale : ActualWidth;
            settings.SettingsWindowHeight = basis is { } tall ? tall.Height / scale : ActualHeight;
            var now = Native.Bounds(this);
            settings.SettingsWindowLeft = Left + (basis is { } at ? (at.X - now.X) / scale : 0);
            settings.SettingsWindowTop = Top + (basis is { } up ? (up.Y - now.Y) / scale : 0);
            settings.SettingsWindowVersion = AppVersion;
            glide.Stop(); restBounds = grownBounds = null; roomFor = null;
        };
        Closed += (_, _) => { CancelColorEdit(); Measurement.Dispose(); app.RequestSave(); app.Flush(); };
        RefreshGroups(); RefreshPage();
    }
    // Temporary room: the window grows to the right and down just enough to show something whole
    // (moving only if the screen edge forces it), and later glides back to exactly where it was.
    private readonly WindowGlide glide;
    private PixelRect? restBounds, grownBounds;
    private string? roomFor;
    private void MakeRoom(string reason, double wider, double taller, bool growOnly = false)
    {
        if (!IsVisible || WindowState != WindowState.Normal) return;
        double scale = Native.GetDpiForWindow(Native.Handle(this)) / 96d;
        // While still gliding back from an earlier expansion, its destination is the size to return to.
        var now = Native.Bounds(this); var rest = restBounds ?? (glide.Running ? glide.Target : now);
        var work = Native.WorkArea(now.X + now.Width / 2, now.Y + now.Height / 2);
        // growOnly (another folder at 1:1): never smaller than it is right now.
        double minWidth = growOnly ? Math.Max(rest.Width, now.Width) : rest.Width, minHeight = growOnly ? Math.Max(rest.Height, now.Height) : rest.Height;
        double width = Math.Min(work.Width, Math.Max(minWidth, Math.Ceiling(now.Width + wider * scale)));
        double height = Math.Min(work.Height, Math.Max(minHeight, Math.Ceiling(now.Height + taller * scale)));
        if (Math.Abs(width - rest.Width) < 1 && Math.Abs(height - rest.Height) < 1) { GiveBackRoom(reason); return; }
        var target = new PixelRect(Math.Clamp(now.X, work.X, Math.Max(work.X, work.Right - width)), Math.Clamp(now.Y, work.Y, Math.Max(work.Y, work.Bottom - height)), width, height);
        restBounds ??= rest; grownBounds = target; roomFor = reason;
        glide.To(target, .52, SettingsMotion.Enabled(app));
    }
    private void GiveBackRoom(string reason)
    {
        if (roomFor != reason || restBounds is not { } rest) return;
        var grown = grownBounds; restBounds = grownBounds = null; roomFor = null;
        if (!IsVisible || WindowState != WindowState.Normal) return;
        // If the window was moved meanwhile, it keeps that move.
        var now = glide.Running ? glide.Target : Native.Bounds(this);
        double dx = grown is { } g ? now.X - g.X : 0, dy = grown is { } h ? now.Y - h.Y : 0;
        glide.To(new PixelRect(rest.X + dx, rest.Y + dy, rest.Width, rest.Height), .52, SettingsMotion.Enabled(app));
    }
    private static string AppVersion => typeof(SettingsWindow).Assembly.GetCustomAttributes(typeof(System.Reflection.AssemblyInformationalVersionAttribute), false)
        .OfType<System.Reflection.AssemblyInformationalVersionAttribute>().FirstOrDefault()?.InformationalVersion.Split('+')[0] ?? "";
    private static UIElement Logo()
    {
        var bitmap = new System.Windows.Media.Imaging.BitmapImage(); bitmap.BeginInit();
        bitmap.UriSource = new Uri("pack://application:,,,/Assets/DesktopBubbles.png"); bitmap.DecodePixelWidth = 80; bitmap.CacheOption = System.Windows.Media.Imaging.BitmapCacheOption.OnLoad;
        bitmap.EndInit(); bitmap.Freeze();
        var logo = new Image { Source = bitmap, Width = 26, Height = 26, Stretch = Stretch.Uniform, Margin = new Thickness(0, 0, 10, 0) };
        RenderOptions.SetBitmapScalingMode(logo, BitmapScalingMode.HighQuality); return logo;
    }
    internal void UpdateStatus() => Title = "DesktopBubbles · " + app.Host.Status;
    internal void RefreshMaterial()
    {
        surface.Background = Ui.AppGlass(app.State.Settings); surface.BorderBrush = Ui.GlassRim(); SetGear(Scope == AppearanceScope.App); Measurement.RefreshInk();
        Ui.RefreshRounding(this);
        preview.Background = Scope switch { AppearanceScope.App => Ui.AppGlass(app.State.Settings), AppearanceScope.Window => Ui.WindowGlass(app.State.Settings, selected), _ => Ui.Glass(app.State.Settings, selected) };
        double radius = AppearanceGeometry.Radius(app.State.Settings.CornerRoundness, preview.Width, preview.Height);
        preview.CornerRadius = new CornerRadius(Math.Clamp(radius, 0, 54));
        if (swatch is not null) swatch.Background = Ui.Brush(CurrentColor());
        if (modeSwatch is not null) modeSwatch.Background = Ui.Brush(ThemePalette.Color(app.State.Settings, Ui.Dark));
        double opacity = Scope == AppearanceScope.Window ? FolderAppearance.Opacity(app.State.Settings) : app.State.Settings.Opacity;
        preview.BorderBrush = !SystemParameters.HighContrast && opacity <= 0 ? Brushes.Transparent : Ui.GlassRim();
        UpdateFolderPreview();
        foreach (var group in app.State.Groups) if (thumbnails.TryGetValue(group.Id, out var thumbnail)) { thumbnail.Background = Ui.Glass(app.State.Settings, group); thumbnail.CornerRadius = new CornerRadius(AppearanceGeometry.Radius(app.State.Settings.CornerRoundness, 56, 56)); }
        RefreshColorDraft();
    }
    internal void RefreshGroups()
    {
        bool changedSelection = selected is null || !app.State.Groups.Contains(selected);
        if (changedSelection) selected = app.State.Groups.FirstOrDefault();
        groups.Children.Clear(); thumbnails.Clear(); selectedRow = null;
        foreach (var group in app.State.Groups)
        {
            var row = new Grid();
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(66) }); row.ColumnDefinitions.Add(new ColumnDefinition());
            var thumb = Preview(group, 56); thumbnails[group.Id] = thumb; thumb.HorizontalAlignment = HorizontalAlignment.Left; row.Children.Add(thumb);
            // Long single words shrink to fit instead of breaking mid-word ("Benchmark s").
            var label = Ui.Text(group.Name, 12, weight: FontWeights.Medium); label.TextWrapping = TextWrapping.NoWrap;
            var fit = new Viewbox { Child = label, StretchDirection = StretchDirection.DownOnly, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(fit, 1); row.Children.Add(fit);
            // Hover sheen: fades in and out and turns around mid-way when the mouse changes its mind.
            var sheen = new Border { CornerRadius = new CornerRadius(12), Opacity = 0, Margin = new Thickness(-8, -10, -8, -10), IsHitTestVisible = false };
            sheen.SetResourceReference(Border.BackgroundProperty, "HoverFill"); Grid.SetColumnSpan(sheen, 2); row.Children.Insert(0, sheen);
            var button = new Button { Style = (Style)FindResource("PlainButton"), Content = row, HorizontalContentAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 0, 0, 9), Padding = new Thickness(8, 10, 8, 10) };
            button.Click += (_, _) => SelectGroup(group);
            button.MouseEnter += (_, _) => SettingsMotion.FadeTo(sheen, group == selected ? 0 : .55, .18);
            button.MouseLeave += (_, _) => SettingsMotion.FadeTo(sheen, 0, .3);
            if (group == selected) selectedRow = button;
            button.ToolTip = group.Name + Loc.T(" · Rechtsklick für Aktionen", " · right-click for actions");
            button.ContextMenu = GroupActionsMenu.Create(app, group); button.AllowDrop = true;
            button.DragOver += (_, e) => { e.Effects = app.DropEffect(e.Data, group); e.Handled = true; };
            button.Drop += (_, e) => { app.ReceiveDrop(group, e.Data, true); e.Handled = true; };
            groups.Children.Add(button);
        }
        if (app.State.Groups.Count == 0) { var empty = Ui.Text(Loc.T("Noch keine Bubbles", "No bubbles yet"), 12, "Muted"); empty.Margin = new Thickness(8, 10, 8, 0); groups.Children.Add(empty); }
        RenderPreview(); if (changedSelection && IsLoaded) RefreshPage(); UpdateStatus();
        Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, PlacePill);
    }
    private Button? selectedRow;
    private Border? colorPill, modePill;
    private FrameworkElement? pageBody; // Everything below the heading and the switch.
    internal FrameworkElement? PageBody => pageBody;
    internal FrameworkElement PagePane => pane;
    private Grid? detailLayer; // Holds the page and the color picker that replaces it.
    // 1:1 widens the window to the right and down until the real-size folder fits whole; 1:3 glides
    // it back to where it was. Sized from the folder's footprint, so the window can start moving
    // before the new preview is even laid out.
    private void FitPreview(bool growOnly = false) => Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, () => FitPreviewNow(growOnly));
    private void FitPreviewNow(bool growOnly = false)
    {
        if (folderViewport is null) return;
        if (previewScale != 1) { GiveBackRoom("preview"); return; }
        var (width, height) = StageSize(1);
        MakeRoom("preview", width - folderViewport.ActualWidth + 2, height - folderViewport.ActualHeight + 2, growOnly);
    }
    // The stage around the preview: its size plus the 8 px frame and the 8 px gap above it.
    private (double Width, double Height) StageSize(double scale) => (PreviewFootprint.Width * scale + 8, PreviewFootprint.Height * scale + 16);
    // 1:3 ↔ 1:1 in three clean steps: the old picture fades out completely; with nothing on show the
    // window glides to its new size; then the new picture, laid on fully transparent, fades in.
    // Nothing visible moves or re-lays out while the window changes size.
    // A switch always runs to its end: clicks meanwhile (a fast double click) are dropped.
    private bool scaleSwitching;
    private void SwitchPreviewScale()
    {
        if (scaleSwitching) return;
        previewScale = previewScale == 1 ? 1d / 3 : 1;
        if (!SettingsMotion.Enabled(app) || !IsLoaded) { UpdateFolderPreview(); FitPreview(); return; }
        scaleSwitching = true;
        if (PreviewScaleButton is not null) SettingsMotion.FlipContent(PreviewScaleButton, previewScale == 1 ? "1:1" : "1:3", clockwise: previewScale == 1);
        var fadeOut = new DoubleAnimation(0, TimeSpan.FromMilliseconds(200)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseIn } };
        fadeOut.Completed += async (_, _) =>
        {
            UpdateFolderPreview(); FitPreviewNow();
            while (glide.Running) await Task.Delay(15);
            var fadeIn = new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(340)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } };
            fadeIn.Completed += (_, _) => scaleSwitching = false;
            preview.BeginAnimation(OpacityProperty, fadeIn);
        };
        preview.BeginAnimation(OpacityProperty, fadeOut);
    }
    // Opening the folder tab: a 1:3 preview that does not fit whole makes the window taller for good
    // (only as much as needed); one that fits leaves the window as it is.
    private void FitFolderTab() => Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, () =>
    {
        if (folderViewport is null || restBounds is not null || !IsVisible || WindowState != WindowState.Normal) return;
        double taller = StageSize(previewScale).Height - folderViewport.ActualHeight + 2;
        if (taller <= 1) return;
        double scale = Native.GetDpiForWindow(Native.Handle(this)) / 96d;
        var now = glide.Running ? glide.Target : Native.Bounds(this); var work = Native.WorkArea(now.X + now.Width / 2, now.Y + now.Height / 2);
        double height = Math.Min(work.Height, Math.Ceiling(now.Height + taller * scale));
        glide.To(new PixelRect(now.X, Math.Clamp(now.Y, work.Y, Math.Max(work.Y, work.Bottom - height)), now.Width, height), .52, SettingsMotion.Enabled(app));
    });
    // Switching bubbles: the old preview fades out completely, only then the new one fades in; never
    // both at once. The selection pill travels over the whole hand-over. Coming from the settings,
    // the whole page changes like a page.
    private BubbleGroup? incoming;
    private const double PreviewOut = .22, PreviewIn = .3;
    private void SelectGroup(BubbleGroup group)
    {
        if (incoming is not null) { incoming = group; GlidePillTo(group, PreviewOut + PreviewIn); return; } // Mid hand-over: just retarget.
        if (group == selected && Scope != AppearanceScope.App) return;
        CancelColorEdit();
        bool fromSettings = Scope == AppearanceScope.App, animate = SettingsMotion.Enabled(app) && IsLoaded;
        if (fromSettings || !animate)
        {
            var before = animate ? SettingsMotion.Snapshot(pane) : null;
            ShowGroup(group);
            if (before is not null && pane.Content is UIElement page) SettingsMotion.PageTransition(pane, new Point(), before, page);
            return;
        }
        incoming = group; GlidePillTo(group, PreviewOut + PreviewIn);
        var fadeOut = new DoubleAnimation(0, TimeSpan.FromSeconds(PreviewOut)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseIn } };
        fadeOut.Completed += (_, _) =>
        {
            var next = incoming; incoming = null;
            if (next is null) return;
            ShowGroup(next);
            preview.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromSeconds(PreviewIn)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
        };
        preview.BeginAnimation(OpacityProperty, fadeOut);
    }
    private void ShowGroup(BubbleGroup group)
    {
        selected = group; if (Scope == AppearanceScope.App) Scope = AppearanceScope.Bubbles;
        RefreshGroups(); RefreshPage();
        // Another folder size: 1:1 makes more room if needed, 1:3 grows the window if the folder no
        // longer fits; neither ever shrinks it here.
        if (Scope == AppearanceScope.Window) { if (previewScale == 1) FitPreview(growOnly: true); else FitFolderTab(); }
    }
    // The pill starts towards the clicked row at once and takes the whole hand-over to get there.
    private void GlidePillTo(BubbleGroup group, double seconds)
    {
        int index = app.State.Groups.IndexOf(group);
        if (index < 0 || index >= groups.Children.Count || groups.Children[index] is not FrameworkElement row || !row.IsVisible) return;
        double y = row.TranslatePoint(new Point(), groups).Y;
        selectionPill.Height = row.ActualHeight; selectionPill.Visibility = Visibility.Visible;
        pillShift.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(pillShift.Y, y, TimeSpan.FromSeconds(seconds)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseInOut } });
        pillY = y;
    }
    // The pill glides from the previous group to the selected one; first placement is instant.
    private void PlacePill()
    {
        if (selectedRow is null || !selectedRow.IsVisible) { selectionPill.Visibility = Visibility.Hidden; return; }
        var y = selectedRow.TranslatePoint(new Point(), groups).Y;
        selectionPill.Height = selectedRow.ActualHeight; selectionPill.Visibility = Visibility.Visible;
        if (pillY is { } there && Math.Abs(there - y) <= .5) return; // Already there or on its way (hand-over glide).
        if (pillY is { } from && Math.Abs(from - y) > .5 && SettingsMotion.Enabled(app)) SettingsMotion.Glide(pillShift, TranslateTransform.YProperty, from, y, new Spring(.4, .86));
        else { pillShift.BeginAnimation(TranslateTransform.YProperty, null); pillShift.Y = y; }
        pillY = y;
    }
    private static string ScopeLabel(AppearanceScope scope) => scope == AppearanceScope.Bubbles ? Loc.T("Miniatur", "Miniature") : scope == AppearanceScope.Window ? Loc.T("Ordner", "Folder") : Loc.T("Einstellungen", "Settings");
    internal void SelectScope(AppearanceScope scope)
    {
        CancelColorEdit();
        // Pages hand over in two beats: between Loc.T("Aussehen", "Appearance") and Loc.T("Einstellungen", "Settings") the whole page,
        // between Miniatur and Ordner only the part below the sliding switch (which slides meanwhile).
        bool animate = scope != Scope && SettingsMotion.Enabled(app) && IsLoaded;
        bool pageChange = (scope == AppearanceScope.App) != (Scope == AppearanceScope.App);
        FrameworkElement? leaving = pageChange ? pane : pageBody;
        var before = animate && leaving is not null ? SettingsMotion.Snapshot(leaving) : null;
        var at = before is not null && leaving is not null && !pageChange ? leaving.TranslatePoint(new Point(), pane) : new Point();
        // 1:1 is a quick look: leaving the folder tab returns to 1:3 and gives the room back.
        if (Scope == AppearanceScope.Window && scope != AppearanceScope.Window && previewScale == 1) { previewScale = 1d / 3; GiveBackRoom("preview"); }
        Scope = scope; RefreshPage();
        if (animate && (pageChange ? pane.Content as UIElement : pageBody) is { } arriving) SettingsMotion.PageTransition(pane, at, before, arriving);
        if (scope == AppearanceScope.Window) FitFolderTab();
    }
    // The language switch (as in Pi Relay): a pill with a round flag knob that shows the language you
    // switch TO, so in German it reads "English" with the British flag on the right. Click, a drag of
    // 8 px either way or the arrow keys switch: the knob glides across first, then the window follows.
    private Button BuildLanguageSwitch()
    {
        const double width = 104, height = 33, knob = 27, travel = width - knob - 6;
        bool english = Loc.English;
        var face = new Border { Width = knob, Height = knob, CornerRadius = new CornerRadius(knob / 2), BorderThickness = new Thickness(2), Child = FlagFace(!english, knob - 4), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(2, 0, 0, 0), Effect = new System.Windows.Media.Effects.DropShadowEffect { BlurRadius = 6, ShadowDepth = 2, Direction = 270, Opacity = .35 } };
        face.SetResourceReference(Border.BorderBrushProperty, "Accent");
        var knobShift = new TranslateTransform(english ? 0 : travel, 0); face.RenderTransform = knobShift;
        var name = Ui.Text(english ? "Deutsch" : "English", 12.5, weight: FontWeights.SemiBold); name.VerticalAlignment = VerticalAlignment.Center; name.HorizontalAlignment = HorizontalAlignment.Left; name.IsHitTestVisible = false;
        var nameShift = new TranslateTransform(english ? 37 : 13, 0); name.RenderTransform = nameShift;
        var track = new Grid(); track.Children.Add(name); track.Children.Add(face);
        var pill = new Border { Width = width, Height = height, CornerRadius = new CornerRadius(height / 2), BorderThickness = new Thickness(1), Child = track };
        pill.SetResourceReference(Border.BackgroundProperty, "ControlFill"); pill.SetResourceReference(Border.BorderBrushProperty, "Line");
        string label = english ? "Auf Deutsch umstellen" : "Switch to English";
        var button = new Button { Style = (Style)FindResource("PlainButton"), Content = pill, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(16, 2, 0, 0), ToolTip = label, Focusable = true };
        System.Windows.Automation.AutomationProperties.SetName(button, label);
        button.MouseEnter += (_, _) => pill.SetResourceReference(Border.BorderBrushProperty, "Accent");
        button.MouseLeave += (_, _) => pill.SetResourceReference(Border.BorderBrushProperty, "Line");
        bool switching = false;
        void Go()
        {
            if (switching) return; switching = true;
            string target = english ? "de" : "en";
            if (!SettingsMotion.Enabled(app)) { app.SetLanguage(target); return; }
            var curve = new CubicEase { EasingMode = EasingMode.EaseOut };
            var glide = new DoubleAnimation(english ? travel : 0, TimeSpan.FromMilliseconds(280)) { EasingFunction = curve };
            glide.Completed += (_, _) => app.SetLanguage(target);
            knobShift.BeginAnimation(TranslateTransform.XProperty, glide);
            nameShift.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(english ? 13 : 37, TimeSpan.FromMilliseconds(280)) { EasingFunction = curve });
            SettingsMotion.FadeTo(name, 0, .14);
        }
        Point? pressed = null; bool dragged = false;
        button.PreviewMouseLeftButtonDown += (_, e) => { pressed = e.GetPosition(button); dragged = false; };
        button.PreviewMouseMove += (_, e) =>
        {
            if (pressed is not { } start || dragged || e.LeftButton != MouseButtonState.Pressed || Math.Abs(e.GetPosition(button).X - start.X) < 8) return;
            dragged = true; Go();
        };
        button.Click += (_, _) => { pressed = null; if (!dragged) Go(); dragged = false; };
        button.PreviewKeyDown += (_, e) => { if (e.Key is Key.Left or Key.Right) { e.Handled = true; Go(); } };
        LanguageSwitch = button;
        return button;
    }
    // A round flag face: Germany (black, red, gold) or the United Kingdom.
    private static FrameworkElement FlagFace(bool english, double size)
    {
        var face = new Grid { Width = size, Height = size, Clip = new EllipseGeometry(new Rect(0, 0, size, size)) };
        if (english)
        {
            var blue = Ui.Brush("#012169"); var red = Ui.Brush("#C8102E");
            face.Children.Add(new System.Windows.Shapes.Rectangle { Fill = blue });
            foreach (var (x1, y1, x2, y2) in new[] { (0.0, 0.0, size, size), (size, 0.0, 0.0, size) })
            {
                face.Children.Add(new System.Windows.Shapes.Line { X1 = x1, Y1 = y1, X2 = x2, Y2 = y2, Stroke = Brushes.White, StrokeThickness = size * .2 });
                face.Children.Add(new System.Windows.Shapes.Line { X1 = x1, Y1 = y1, X2 = x2, Y2 = y2, Stroke = red, StrokeThickness = size * .07 });
            }
            face.Children.Add(new System.Windows.Shapes.Rectangle { Fill = Brushes.White, Height = size / 3 });
            face.Children.Add(new System.Windows.Shapes.Rectangle { Fill = Brushes.White, Width = size / 3 });
            face.Children.Add(new System.Windows.Shapes.Rectangle { Fill = red, Height = size / 5 });
            face.Children.Add(new System.Windows.Shapes.Rectangle { Fill = red, Width = size / 5 });
        }
        else
        {
            var stripes = new UniformGrid { Rows = 3, Columns = 1 };
            foreach (var color in new[] { "#000000", "#DD0000", "#FFCE00" }) stripes.Children.Add(new System.Windows.Shapes.Rectangle { Fill = Ui.Brush(color) });
            face.Children.Add(stripes);
        }
        return face;
    }
    // After a language switch: every text of the window in the new language, with a page hand-over.
    internal void Retranslate()
    {
        CancelColorEdit();
        var before = SettingsMotion.Enabled(app) && IsLoaded ? SettingsMotion.Snapshot(pane) : null;
        ApplyChromeTexts(); Measurement.RefreshTexts();
        RefreshGroups(); RefreshPage();
        if (before is not null && pane.Content is UIElement page) SettingsMotion.PageTransition(pane, new Point(), before, page);
    }
    private void ApplyChromeTexts()
    {
        string close = Loc.T("Verwaltung schließen", "Close management");
        closeButton.ToolTip = close; System.Windows.Automation.AutomationProperties.SetName(closeButton, close);
        createButton.Content = Loc.T("Neu", "New"); createButton.ToolTip = Loc.T("Neue Bubble", "New bubble");
        settingsButton.ToolTip = Loc.T("Anwendung und allgemeine Einstellungen", "App and general settings");
        System.Windows.Automation.AutomationProperties.SetName(settingsButton, Loc.T("Einstellungen", "Settings"));
    }
    internal void RefreshPage()
    {
        CancelColorEdit();
        var layout = new DockPanel { LastChildFill = true };
        var header = new StackPanel(); DockPanel.SetDock(header, Dock.Top); layout.Children.Add(header);
        var headingRow = new Grid { Height = 40 };
        var heading = Ui.Text(Scope == AppearanceScope.App ? Loc.T("Einstellungen", "Settings") : Loc.T("Aussehen", "Appearance"), 27, weight: FontWeights.SemiBold); heading.TextAlignment = TextAlignment.Center; heading.VerticalAlignment = VerticalAlignment.Center;
        // The back arrow sits right before the title: no background, it swells on hover, and its
        // generous padding makes a click near it count too.
        var titleLine = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
        if (Scope == AppearanceScope.App)
        {
            headingRow.Margin = new Thickness(0, 0, 0, 24);
            var arrow = Ui.Symbol("\uE72B", 20); arrow.SetResourceReference(TextBlock.ForegroundProperty, "Ink");
            var back = new Button { Style = (Style)FindResource("PlainButton"), Content = arrow, Padding = new Thickness(14, 10, 12, 10), Margin = new Thickness(-26, -12, 0, -12), VerticalAlignment = VerticalAlignment.Center, ToolTip = Loc.T("Zurück", "Back") };
            back.Click += (_, _) => SelectScope(AppearanceScope.Bubbles);
            System.Windows.Automation.AutomationProperties.SetName(back, Loc.T("Zurück zur Miniaturansicht", "Back to the miniature view"));
            SettingsMotion.Swell(arrow);
            titleLine.Children.Add(back);
        }
        titleLine.Children.Add(heading);
        // Right of Loc.T("Einstellungen", "Settings"): the language switch.
        if (Scope == AppearanceScope.App) titleLine.Children.Add(BuildLanguageSwitch());
        headingRow.Children.Add(titleLine); header.Children.Add(headingRow);
        SetGear(Scope == AppearanceScope.App);
        if (Scope == AppearanceScope.App) lastTabScope = AppearanceScope.Bubbles;

        if (Scope != AppearanceScope.App)
        {
            // One rounded track; the accent pill slides from the last view to this one.
            var scopes = new[] { AppearanceScope.Bubbles, AppearanceScope.Window };
            int previousTab = Array.IndexOf(scopes, lastTabScope);
            var tabs = SettingsMotion.Segments(scopes.Select(ScopeLabel).ToArray(), Array.IndexOf(scopes, Scope), SettingsMotion.Enabled(app) ? previousTab : -1,
                index => SelectScope(scopes[index]), index => scopes[index] == AppearanceScope.Bubbles ? Loc.T("Mini-Bubbles auf dem Desktop", "Mini bubbles on the desktop") : Loc.T("Geöffnetes App-Raster", "Opened app grid"));
            tabs.Margin = new Thickness(0, 16, 0, 18);
            header.Children.Add(tabs);
            lastTabScope = Scope;
        }
        var content = new DockPanel { LastChildFill = true }; layout.Children.Add(content); pageBody = content;
        var root = new StackPanel(); var settings = app.State.Settings;
        modePill = null;
        swatch = null; colorPill = null; scaleSwitching = false; ColorButton = null; GlassSelector = null; folderCanvas = null; folderStage = null; folderViewport = null; previewDimensions = null; PreviewScaleButton = null; LinkColorsCheckBox = null;
        FrostedFoldersButton = null; TransparencySlider = null; TransparencyValue = null;
        modeSwatch = null; ModeColorButton = null; modeAction = null; modeApplyButton = null; themeSelector = null;
        if (preview.Parent is Panel previous) previous.Children.Remove(preview);
        if (Scope != AppearanceScope.Window)
        {
            var colorRow = new Grid { MinHeight = Scope == AppearanceScope.App ? 80 : 108 };
            colorRow.ColumnDefinitions.Add(new ColumnDefinition());
            if (Scope == AppearanceScope.Bubbles) { colorRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(116) }); colorRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(108) }); }
            var controls = new StackPanel(); controls.Children.Add(Ui.Text(Scope == AppearanceScope.App ? Loc.T("Akzentfarbe", "Accent color") : Loc.T("Farbe", "Color"), 15, weight: FontWeights.SemiBold));
            // The colour circle with a pill folded out to its right, as tall and round as the circle.
            // Its width fits both Loc.T("Ändern", "Change") and Loc.T("Anwenden", "Apply"); only the text changes.
            swatch = new Border { Width = 34, Height = 34, CornerRadius = new CornerRadius(17), BorderBrush = Brushes.White, BorderThickness = new Thickness(1), VerticalAlignment = VerticalAlignment.Center };
            ColorButton = new Button { Style = (Style)FindResource("PillSegment"), Content = Loc.T("Ändern", "Change"), Width = 98 };
            ColorButton.Click += (_, _) => { if (Picker is null) OpenPicker(); else ApplyColorEdit(); };
            colorPill = SettingsMotion.Pill(swatch, ColorButton); colorPill.Margin = new Thickness(0, 12, 0, 0);
            controls.Children.Add(colorPill); colorRow.Children.Add(controls);
            if (Scope == AppearanceScope.Bubbles)
            {
                var glass = new StackPanel { Margin = new Thickness(0, 0, 12, 0) }; glass.Children.Add(Ui.Text(Loc.T("Glas", "Glass"), 15, weight: FontWeights.SemiBold));
                GlassSelector = new ComboBox { ItemsSource = new[] { Loc.T("Klar", "Clear"), Loc.T("Matt", "Matte"), "Liquid" }, SelectedIndex = settings.LiquidGlass ? 2 : settings.Glass > .65 ? 1 : 0, MinWidth = 0, Margin = new Thickness(0, 12, 0, 0), FontSize = 14 };
                GlassSelector.ToolTip = Loc.T("Gemeinsamer Glasstil: Klar ist leichter, Matt dichter. Liquid bricht den echten Hintergrund an den Kanten wie eine Glaslinse und gilt für Miniaturen und Ordner.", "Shared glass style: Clear is lighter, Matte denser. Liquid refracts the real background at the edges like a glass lens and applies to miniatures and folders.");
                GlassSelector.SelectionChanged += (_, _) =>
                {
                    bool liquid = GlassSelector.SelectedIndex == 2, toggled = liquid != settings.LiquidGlass;
                    settings.LiquidGlass = liquid;
                    if (!liquid) settings.Glass = GlassSelector.SelectedIndex == 1 ? .85 : .45;
                    app.ApplyAppearance();
                    if (toggled) Dispatcher.BeginInvoke(RefreshPage); // Show or hide the strength slider.
                };
                glass.Children.Add(GlassSelector); Grid.SetColumn(glass, 1); colorRow.Children.Add(glass);
                preview.Width = preview.Height = 108; preview.Padding = new Thickness(12); preview.BorderThickness = new Thickness(1); preview.VerticalAlignment = VerticalAlignment.Top;
                Grid.SetColumn(preview, 2); colorRow.Children.Add(preview);
            }
            // On every page the colour row comes first; on the settings page Loc.T("Allgemein", "General") follows it.
            DockPanel.SetDock(colorRow, Dock.Top); content.Children.Add(colorRow);
            if (Scope == AppearanceScope.App) AddGeneralList(root);
            if (Scope == AppearanceScope.App)
            {
                colorRow.ColumnDefinitions[0].Width = new GridLength(196);
                colorRow.ColumnDefinitions.Add(new ColumnDefinition());
                var options = new StackPanel { Margin = new Thickness(8, 0, 0, 0) };
                options.Children.Add(Ui.Text(Loc.T("Farbmodus", "Color mode"), 15, weight: FontWeights.SemiBold));
                var themes = new[] { Loc.T("Hell", "Light"), Loc.T("Dunkel", "Dark"), Loc.T("Windows-Standard", "Windows default") }; var values = new[] { "Light", "Dark", "System" };
                var theme = new ComboBox { ItemsSource = themes, SelectedIndex = Array.IndexOf(values, settings.Theme), Style = (Style)FindResource("PillCombo"), Height = 34 };
                System.Windows.Automation.AutomationProperties.SetName(theme, Loc.T("Farbmodus der Anwendung", "App color mode"));
                theme.SelectionChanged += (_, _) => { if (theme.SelectedIndex >= 0) { settings.Theme = values[theme.SelectedIndex]; app.ApplySettings(settings); } }; themeSelector = theme;
                // Like the app colour: the mode colour as a circle with a pill folded out to its right.
                // The pill opens its list as one piece with itself (like Glas): its lower corners square
                // off and the list grows out of it, exactly as wide as the pill.
                modeSwatch = new Border { Width = 34, Height = 34, CornerRadius = new CornerRadius(17), Background = Ui.Brush(ThemePalette.Color(settings, Ui.Dark)), BorderBrush = Brushes.White, BorderThickness = new Thickness(1) };
                ModeColorButton = Ui.Button("", () => { if (!editingModeColor) { CancelColorEdit(); OpenPicker(modeColor: true); } }); ModeColorButton.Content = modeSwatch;
                ModeColorButton.Style = (Style)FindResource("PlainButton"); ModeColorButton.Width = ModeColorButton.Height = 34; ModeColorButton.Padding = new Thickness(0); SettingsMotion.Swell(modeSwatch, 1.08);
                ModeColorButton.ToolTip = Ui.Dark ? Loc.T("Dunkle Modusfarbe ändern · Flächen und Steuerelemente", "Change the dark mode color · surfaces and controls") : Loc.T("Helle Modusfarbe ändern · Flächen und Steuerelemente", "Change the light mode color · surfaces and controls");
                System.Windows.Automation.AutomationProperties.SetName(ModeColorButton, Loc.T("Modusfarbe ändern", "Change mode color"));
                modeAction = new ContentControl { Content = theme, Width = 172, HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch };
                var modeRow = new StackPanel { Orientation = Orientation.Horizontal }; modeRow.Children.Add(ModeColorButton); modeRow.Children.Add(modeAction);
                var pill = new Border { CornerRadius = new CornerRadius(18), BorderThickness = new Thickness(1), Height = 36, Child = modeRow, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 12, 0, 0) };
                pill.SetResourceReference(Border.BackgroundProperty, "ControlFill"); pill.SetResourceReference(Border.BorderBrushProperty, "Line");
                modePill = pill; SettingsMotion.ShapeWith(theme, pill);
                theme.Loaded += (_, _) =>
                {
                    if (theme.Template?.FindName("PART_Popup", theme) is System.Windows.Controls.Primitives.Popup popup) popup.PlacementTarget = pill;
                    if (theme.Template?.FindName("Drop", theme) is Border drop) drop.SetBinding(WidthProperty, new System.Windows.Data.Binding(nameof(ActualWidth)) { Source = pill });
                };
                options.Children.Add(pill);
                Grid.SetColumn(options, 1); colorRow.Children.Add(options);
            }
        }
        bool frosted = Scope == AppearanceScope.Window && FolderAppearance.Frosted(settings);
        double opacity = Scope switch { AppearanceScope.App => settings.AppOpacity, AppearanceScope.Window => FolderAppearance.Opacity(settings), _ => settings.Opacity };
        if (!frosted)
        {
            TransparencySlider = AddSlider(root, Loc.T("Transparenz", "Transparency"), 5, Scope == AppearanceScope.App ? 80 : 100,
                (1 - opacity) * 100, value =>
                {
                    double next = 1 - value / 100;
                    if (Scope == AppearanceScope.App) settings.AppOpacity = next;
                    else if (Scope == AppearanceScope.Window) FolderAppearance.SetTransparency(settings, value);
                    else settings.Opacity = next;
                    app.ApplyAppearance();
                }, value => $"{value:0} %", onDemand: Scope == AppearanceScope.App, out var shownValue);
            TransparencyValue = Scope == AppearanceScope.App ? shownValue : null;
            System.Windows.Automation.AutomationProperties.SetName(TransparencySlider, Loc.T("Transparenz · ", "Transparency · ") + ScopeLabel(Scope));
            if (Scope != AppearanceScope.App) TransparencySlider.ToolTip = Scope == AppearanceScope.Bubbles ? Loc.T("Gilt für alle Miniaturen. 100 % blendet Fläche und Rahmen aus. App-Symbole bleiben sichtbar.", "Applies to all miniatures. 100 % hides surface and outline. App icons stay visible.") : Loc.T("Gilt für alle Ordner. 100 % blendet Fläche und Rahmen aus. App-Symbole bleiben sichtbar.", "Applies to all folders. 100 % hides surface and outline. App icons stay visible.");
        }
        LiquidStrengthSlider = null;
        if (Scope != AppearanceScope.App && settings.LiquidGlass)
        {
            // One shared value, shown on both tabs right below the transparency.
            LiquidStrengthSlider = AddSlider(root, Loc.T("Liquid-Stärke", "Liquid strength"), 0, 100, settings.LiquidStrength * 100, value => { settings.LiquidStrength = value / 100; app.ApplyAppearance(); }, value => $"{value:0} %");
            System.Windows.Automation.AutomationProperties.SetName(LiquidStrengthSlider, Loc.T("Liquid-Stärke · ", "Liquid strength · ") + ScopeLabel(Scope));
            LiquidStrengthSlider.ToolTip = Loc.T("Wie tief die Glaskante ist und wie stark sie den Hintergrund bricht. Gilt gemeinsam für Miniaturen und Ordner; Ordner übernehmen sie beim nächsten Öffnen.", "How deep the glass edge is and how strongly it refracts the background. Shared by miniatures and folders; folders take it on when next opened.");
        }
        SizeSlider = null;
        if (Scope == AppearanceScope.Window)
        {
            int columns = settings.Columns;
            SizeSlider = AddSlider(root, Loc.T("Größe", "Size"), columns * 76 + 48, columns * 160 + 48, columns * settings.TileSize + 48,
                value => { settings.TileSize = (value - 48) / columns; app.ApplyAppearance(); }, value => $"{value:0} px");
            SizeSlider.ToolTip = Loc.T("Breite bei 100 % Windows-Skalierung. Symbole und Kontur wachsen mit. Gilt für alle Ordner.", "Width at 100 % Windows scaling. Icons and outline grow with it. Applies to all folders.");
            var previewBar = new DockPanel { Margin = new Thickness(0, 12, 0, 0) };
            // One pill: the round scale button on the right, Loc.T("Milchglas", "Frosted") permanently folded out to its left.
            PreviewScaleButton = new Button { Style = (Style)FindResource("PillSegment"), Content = previewScale == 1 ? "1:1" : "1:3", Width = 34, Padding = new Thickness(0), Background = Brushes.Transparent };
            PreviewScaleButton.Click += (_, _) => SwitchPreviewScale();
            PreviewScaleButton.ToolTip = Loc.T("Zwischen verkleinerter Vorschau und Originalgröße wechseln. 1:1 entspricht der aktuellen Windows-Skalierung.", "Switch between the reduced preview and the original size. 1:1 matches the current Windows scaling.");
            var scaleCircle = new Border { Width = 34, Height = 34, CornerRadius = new CornerRadius(17), Child = PreviewScaleButton };
            scaleCircle.SetResourceReference(Border.BackgroundProperty, "HoverFill");
            FrostedFoldersButton = new Button { Style = (Style)FindResource("PillSegment"), Content = Loc.T("Milchglas", "Frosted"), Padding = new Thickness(14, 0, 12, 0) };
            FrostedFoldersButton.Click += (_, _) => { settings.FrostedFolders = !settings.FrostedFolders; app.ApplyAppearance(); RefreshPage(); };
            FrostedFoldersButton.Background = frosted ? Ui.Brush("#087F4B") : Brushes.Transparent;
            FrostedFoldersButton.Foreground = frosted ? Brushes.White : Ui.Resource("Ink");
            FrostedFoldersButton.ToolTip = frosted ? Loc.T("Milchglas ausschalten · normale Farbe und Transparenz wieder verwenden", "Turn frosted glass off · use the normal color and transparency again") : Loc.T("Milchglas für Ordner einschalten", "Turn on frosted glass for folders");
            System.Windows.Automation.AutomationProperties.SetName(FrostedFoldersButton, frosted ? Loc.T("Milchglas für Ordner ausschalten", "Turn off frosted glass for folders") : Loc.T("Milchglas für Ordner einschalten", "Turn on frosted glass for folders"));
            if (settings.LiquidGlass)
            {
                FrostedFoldersButton.IsEnabled = false;
                ToolTipService.SetShowOnDisabled(FrostedFoldersButton, true);
                FrostedFoldersButton.ToolTip = Loc.T("Liquid ist aktiv und hat Vorrang vor Milchglas. Unter Miniaturen → Glas umstellen.", "Liquid is active and takes precedence over frosted glass. Change it under Miniature → Glass.");
            }
            var previewActions = SettingsMotion.Pill(scaleCircle, FrostedFoldersButton, circleRight: true);
            DockPanel.SetDock(previewActions, Dock.Right); previewBar.Children.Add(previewActions);
            previewDimensions = Ui.Text("", 12, "Muted"); previewDimensions.VerticalAlignment = VerticalAlignment.Center; previewBar.Children.Add(previewDimensions); root.Children.Add(previewBar);
            folderStage = new Grid { Background = Brushes.Transparent, Margin = new Thickness(0, 8, 0, 0), HorizontalAlignment = HorizontalAlignment.Center };
            preview.Padding = new Thickness(0); preview.BorderThickness = new Thickness(1d / 3); preview.HorizontalAlignment = HorizontalAlignment.Center; preview.VerticalAlignment = VerticalAlignment.Center;
            folderStage.Children.Add(preview);
            folderViewport = new ScrollViewer { Content = folderStage, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
            root.Children.Add(folderViewport);
        }
        RoundingSlider = null;
        if (Scope == AppearanceScope.Bubbles)
        {
            SizeSlider = AddSlider(root, Loc.T("Größe", "Size"), 48, 144, settings.MiniatureSize, value => { settings.MiniatureSize = value; app.ApplyAppearance(); }, value => $"{value:0} px");
            SizeSlider.ToolTip = Loc.T("Kantenlänge der Miniatur bei 100 % Windows-Skalierung. Gilt für alle Miniaturen; die Beschriftung bleibt lesbar.", "Edge length of the miniature at 100 % Windows scaling. Applies to all miniatures; the label stays readable.");
            RoundingSlider = AddSlider(root, Loc.T("Eckenrundung", "Corner rounding"), 0, 50, settings.CornerRoundness, value => { settings.CornerRoundness = value; app.ApplyAppearance(); }, value => $"{value:0} %");
            RoundingSlider.ToolTip = Loc.T("Gemeinsame Rundung als Anteil der kürzeren Kante. Miniatur und Ordner bleiben proportional gleich gerundet.", "Shared rounding as a share of the shorter edge. Miniature and folder stay proportionally equally rounded.");
        }
        if (Scope == AppearanceScope.App) AddTools(root);
        ScrollViewer? pageScroll = null;
        if (Scope == AppearanceScope.Window && folderViewport is not null)
        {
            root.Children.Remove(folderViewport);
            var folderLayout = new Grid();
            folderLayout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); folderLayout.RowDefinitions.Add(new RowDefinition());
            folderLayout.Children.Add(root); Grid.SetRow(folderViewport, 1); folderLayout.Children.Add(folderViewport); standardDetails = folderLayout;
        }
        else
        {
            pageScroll = new ScrollViewer { Content = root, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
            Divider.Track(pageScroll); SettingsMotion.EdgeFade(pageScroll, 18); SettingsMotion.SmoothWheel(pageScroll); standardDetails = pageScroll;
        }
        if (folderViewport is not null) { SettingsMotion.AutoHideScrollBar(folderViewport); SettingsMotion.SmoothWheel(folderViewport); }
        colorOverlay = new ContentControl { Visibility = Visibility.Collapsed, HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Top };
        Panel.SetZIndex(colorOverlay, 1);
        detailLayer = new Grid(); detailLayer.Children.Add(standardDetails); detailLayer.Children.Add(colorOverlay); content.Children.Add(detailLayer);
        pane.Content = layout; RenderPreview(); RefreshMaterial();
        if (IsLoaded) Ui.Backdrop(this, settings);
    }
    private static Slider AddSlider(Panel root, string label, double minimum, double maximum, double value, Action<double> changed, Func<double, string> format)
        => AddSlider(root, label, minimum, maximum, value, changed, format, onDemand: false, out _);
    // onDemand: the slider runs the full width and its value appears right of the title only while
    // it is being moved (and briefly after), fading out once it is let go. The value's place is kept
    // free all the time, so nothing changes size when it shows.
    private static Slider AddSlider(Panel root, string label, double minimum, double maximum, double value, Action<double> changed, Func<double, string> format, bool onDemand, out TextBlock number)
    {
        // Title and slider row share one grip area, from the title down to the value.
        var zone = new StackPanel { Background = Brushes.Transparent };
        var title = Ui.Text(label, 13, weight: FontWeights.SemiBold);
        var shown = Ui.Text(format(value), 12); shown.VerticalAlignment = VerticalAlignment.Center; number = shown;
        var row = new DockPanel();
        if (onDemand)
        {
            var titleLine = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 8, 0, 5) };
            titleLine.Children.Add(title); shown.Margin = new Thickness(10, 0, 0, 0); shown.Opacity = 0; shown.MinWidth = 40; titleLine.Children.Add(shown);
            zone.Children.Add(titleLine);
        }
        else
        {
            title.Margin = new Thickness(0, 8, 0, 5); zone.Children.Add(title);
            shown.Width = 58; shown.TextAlignment = TextAlignment.Right; DockPanel.SetDock(shown, Dock.Right); row.Children.Add(shown);
        }
        var slider = new Slider { Minimum = minimum, Maximum = maximum, Value = value, TickFrequency = 1, IsSnapToTickEnabled = true, SmallChange = 1, LargeChange = 10 };
        System.Windows.Automation.AutomationProperties.SetName(slider, label);
        var linger = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMilliseconds(900) };
        linger.Tick += (_, _) =>
        {
            // Still held: keep showing it until the slider is let go.
            if (zone.IsMouseCaptureWithin && Mouse.LeftButton == MouseButtonState.Pressed) return;
            linger.Stop(); SettingsMotion.FadeTo(shown, 0, .35);
        };
        slider.ValueChanged += (_, _) =>
        {
            shown.Text = format(slider.Value); changed(slider.Value);
            if (onDemand) { SettingsMotion.FadeTo(shown, 1, .15); linger.Stop(); linger.Start(); }
        };
        if (onDemand) zone.Unloaded += (_, _) => linger.Stop();
        row.Children.Add(slider); zone.Children.Add(row);
        SettingsMotion.SmoothZone(zone, slider); root.Children.Add(zone); return slider;
    }
    private string CurrentColor() => Scope == AppearanceScope.App ? app.State.Settings.AppColor : AppearancePreferences.Color(app.State.Settings, selected);
    internal void OpenPicker(bool modeColor = false)
    {
        if (Picker is not null || ColorButton is null || colorOverlay is null || standardDetails is null) return;
        editingModeColor = modeColor; editingDarkMode = Ui.Dark;
        Picker = new ColorPickerPanel(modeColor ? ThemePalette.Color(app.State.Settings, editingDarkMode) : CurrentColor(), modeColor ? editingDarkMode ? app.State.Settings.DarkModeOpacity : app.State.Settings.LightModeOpacity : null); Picker.Edited += RefreshColorDraft; Picker.CancelRequested += CancelColorEdit;
        colorOverlay.Content = new ScrollViewer { Content = Picker, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, Margin = new Thickness(0, 8, 0, 0) };
        colorOverlay.Visibility = Visibility.Visible;
        // The sliders themselves fade out completely, then the picker fades in (no picture of them).
        var details = standardDetails;
        if (SettingsMotion.Enabled(app) && IsLoaded) SettingsMotion.Handover(details, colorOverlay, left: () => { if (Picker is not null) details.Visibility = Visibility.Hidden; });
        else details.Visibility = Visibility.Hidden;
        var apply = ColorButton;
        if (modeColor && modeAction is not null)
        {
            // The mode pill's segment becomes Loc.T("Anwenden", "Apply"), like the app colour's.
            modeApplyButton = new Button { Style = (Style)FindResource("PillSegment"), Content = Loc.T("Anwenden", "Apply"), Height = 34 }; modeApplyButton.Click += (_, _) => ApplyColorEdit();
            modeAction.Content = modeApplyButton; apply = modeApplyButton; ColorButton.IsEnabled = false;
        }
        SettingsMotion.SwapContent(apply, Loc.T("Anwenden", "Apply")); apply.Foreground = Brushes.White; apply.IsDefault = true;
        // The whole pill turns green, also around the colour circle.
        var greenPill = apply == ColorButton ? colorPill : modePill;
        if (greenPill is not null) SettingsMotion.TintPill(greenPill, Ui.Brush("#087F4B").Color, SettingsMotion.Enabled(app));
        else apply.Background = Ui.Brush("#087F4B");
        RefreshColorDraft(); Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Input, () => Picker?.Wheel.Focus());
        Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, () =>
        {
            // The window grows just enough to show the whole picker; closing gives the room back.
            if (Picker is not null && colorOverlay?.Content is ScrollViewer viewer && viewer.ExtentHeight - viewer.ViewportHeight > .5)
                MakeRoom("picker", 0, viewer.ExtentHeight - viewer.ViewportHeight + 4);
        });
    }
    private void RefreshColorDraft()
    {
        if (Picker is null) return;
        if (editingModeColor)
        {
            if (modeApplyButton is not null) modeApplyButton.IsEnabled = Picker.IsValid;
            if (modeSwatch is not null) modeSwatch.Background = Ui.Brush(Picker.SelectedHex);
            Ui.ApplyTheme(app.State.Settings, Picker.SelectedHex, Picker.SelectedOpacity); surface.Background = Ui.AppGlass(app.State.Settings);
            return;
        }
        if (ColorButton is not null) ColorButton.IsEnabled = Picker.IsValid;
        if (swatch is not null) swatch.Background = Ui.Brush(Picker.SelectedHex);
        if (Scope == AppearanceScope.App) Ui.SetAccent(Picker.SelectedHex); // Sliders and selections show the draft; the window stays neutral.
        else preview.Background = Ui.ColorDraft(app.State.Settings, Picker.SelectedHex);
    }
    internal void ApplyColorEdit()
    {
        if (Picker is null || !Picker.IsValid) return;
        string color = Picker.SelectedHex;
        if (editingModeColor)
        {
            if (editingDarkMode) { app.State.Settings.DarkModeColor = color; app.State.Settings.DarkModeOpacity = Picker.SelectedOpacity; }
            else { app.State.Settings.LightModeColor = color; app.State.Settings.LightModeOpacity = Picker.SelectedOpacity; }
            CancelColorEdit(); app.ApplySettings(app.State.Settings); return;
        }
        if (Scope == AppearanceScope.App) app.State.Settings.AppColor = color;
        else AppearancePreferences.SetColor(app.State, selected, color);
        CancelColorEdit(); app.ApplyAppearance();
    }
    internal void CancelColorEdit()
    {
        if (Picker is null) return;
        Picker.Edited -= RefreshColorDraft; Picker.CancelRequested -= CancelColorEdit; Picker = null;
        if (editingModeColor)
        {
            editingModeColor = false; Ui.ApplyTheme(app.State.Settings);
            if (modeApplyButton is not null) modeApplyButton.IsDefault = false;
            if (modeAction is not null) modeAction.Content = themeSelector;
            modeApplyButton = null;
        }
        else Ui.SetAccent(app.State.Settings.AppColor); // Drop an unapplied accent draft.
        // Back the same way: the picker fades out completely, then the sliders fade in.
        if (standardDetails is not null) standardDetails.Visibility = Visibility.Visible;
        if (colorOverlay is { } overlay)
        {
            void Leave() { if (Picker is null) { overlay.Content = null; overlay.Visibility = Visibility.Collapsed; } }
            if (IsVisible && SettingsMotion.Enabled(app) && standardDetails is not null) SettingsMotion.Handover(overlay, standardDetails, Leave);
            else Leave();
        }
        if (ColorButton is not null)
        {
            SettingsMotion.SwapContent(ColorButton, Loc.T("Ändern", "Change")); ColorButton.Background = Brushes.Transparent; ColorButton.Foreground = Ui.Resource("Ink"); ColorButton.IsDefault = false; ColorButton.IsEnabled = true;
            if (IsVisible) ColorButton.Focus();
        }
        foreach (var pill in new[] { colorPill, modePill })
            if (pill is not null && pill.Background is not null && pill.Background != Ui.Resource("ControlFill")) SettingsMotion.TintPill(pill, null, IsVisible && SettingsMotion.Enabled(app));
        GiveBackRoom("picker");
        RefreshMaterial();
    }
    internal void OpenPickerForTest() => OpenPicker();
    private void RenderPreview()
    {
        if (Scope == AppearanceScope.App) return;
        if (Scope == AppearanceScope.Bubbles) { preview.Child = Preview(selected, 82, false); return; }
        folderCanvas = new Canvas { IsHitTestVisible = false };
        foreach (var entry in selected?.Items ?? [])
        {
            var image = new Image { Stretch = Stretch.Uniform }; folderCanvas.Children.Add(image); _ = SetIcon(image, app.Resolve(entry.Target));
        }
        preview.Child = new Viewbox { Stretch = Stretch.Fill, Child = folderCanvas };
        UpdateFolderPreview();
    }
    private void UpdateFolderPreview()
    {
        if (Scope != AppearanceScope.Window || folderCanvas is null || folderStage is null) return;
        var footprint = PreviewFootprint; var settings = app.State.Settings;
        preview.Width = footprint.Width * previewScale; preview.Height = footprint.Height * previewScale;
        preview.BorderThickness = new Thickness(previewScale);
        preview.CornerRadius = new CornerRadius(AppearanceGeometry.Radius(settings.CornerRoundness, footprint.Width, footprint.Height) * previewScale);
        folderStage.Width = preview.Width + 8; folderStage.Height = preview.Height + 8;
        folderCanvas.Width = footprint.Width; folderCanvas.Height = footprint.Height;
        folderCanvas.Clip = new RectangleGeometry(new Rect(0, 0, footprint.Width, footprint.Height));
        double icon = Math.Min(112, settings.TileSize * 72 / 116);
        for (int i = 0; i < folderCanvas.Children.Count; i++)
        {
            var image = (Image)folderCanvas.Children[i]; image.Width = image.Height = icon;
            Canvas.SetLeft(image, 22 + (i % settings.Columns) * settings.TileSize + (settings.TileSize - icon) / 2);
            Canvas.SetTop(image, 22 + (i / settings.Columns) * settings.TileSize + (settings.TileSize - icon) / 2);
        }
        if (previewDimensions is not null) previewDimensions.Text = Loc.T($"{footprint.Width:0} × {footprint.Height:0} px · Vorschau", $"{footprint.Width:0} × {footprint.Height:0} px · preview");
        if (PreviewScaleButton is not null) SettingsMotion.SwapContent(PreviewScaleButton, previewScale == 1 ? "1:1" : "1:3");
    }
    private Border Preview(BubbleGroup? group, double size, bool material = true)
    {
        var grid = new UniformGrid { Rows = 3, Columns = 3 };
        var border = new Border { Width = size, Height = size, CornerRadius = new CornerRadius(AppearanceGeometry.Radius(app.State.Settings.CornerRoundness, size, size)), Background = material ? Ui.Glass(app.State.Settings, group) : Brushes.Transparent, Padding = material ? new Thickness(7) : new Thickness(0), Child = grid };
        foreach (var entry in group?.Items.Take(9) ?? []) { var image = new Image { Margin = new Thickness(2), Stretch = Stretch.Uniform }; grid.Children.Add(image); _ = SetIcon(image, app.Resolve(entry.Target)); }
        if (group is null || group.Items.Count == 0) for (int i = 0; i < 9; i++) grid.Children.Add(new Border { CornerRadius = new CornerRadius(3), Background = Ui.Resource("Muted"), Opacity = .16, Margin = new Thickness(3) });
        return border;
    }
    private async Task SetIcon(Image image, string target) => image.Source = await app.Icons.Get(target);
    // Loc.T("Allgemein", "General"), right below the colour row: starting with Windows first, the auto close second to
    // last and the shared bubble colours last, right above the transparency.
    private void AddGeneralList(StackPanel root)
    {
        var label = Ui.Text(Loc.T("Allgemein", "General"), 17, weight: FontWeights.SemiBold); label.Margin = new Thickness(0, 6, 0, 4); root.Children.Add(label);
        CheckBox Check(string text, bool value, Action<bool> set)
        {
            var box = new CheckBox { Content = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap }, IsChecked = value };
            box.Click += (_, _) => { bool next = box.IsChecked == true; try { set(next); } catch (Exception ex) { box.IsChecked = !next; Ui.Error(ex); } }; root.Children.Add(box);
            return box;
        }
        bool auto = false, otherStartup = false;
        try { auto = StartupService.EnabledFor(app.Portable, app.DataDirectory); otherStartup = !auto && StartupService.HasRegistration; } catch (Exception ex) { Log.Write(ex.Message); }
        var startup = Check(Loc.T("Mit Windows starten", "Start with Windows"), auto, value => StartupService.Set(value, app.Portable, app.DataDirectory));
        startup.ToolTip = otherStartup
            ? Loc.T("Eine andere DesktopBubbles-Ausgabe oder ein anderer Datenordner ist für den Windows-Start eingetragen. Aktiviere diese Option, um stattdessen diese Ausgabe mit ihren aktuellen Gruppen zu starten.", "Another DesktopBubbles copy or another data folder is registered to start with Windows. Turn this on to start this copy with its current groups instead.")
            : Loc.T("Startet diese Ausgabe von DesktopBubbles mit genau ihrem aktuellen Datenordner.", "Starts this copy of DesktopBubbles with exactly its current data folder.");
        Check(Loc.T("Desktop-Originale nach Übernahme entfernen", "Remove desktop originals after adopting them"), app.State.Settings.MoveDesktopShortcuts, value => { app.State.Settings.MoveDesktopShortcuts = value; app.RequestSave(); });
        var collect = Check(Loc.T("Von Updates neu angelegte Verknüpfungen einsammeln", "Collect shortcuts recreated by updates"), app.State.Settings.CollectDesktopDuplicates, value => { app.State.Settings.CollectDesktopDuplicates = value; app.RequestSave(); if (value) app.Duplicates?.Scan(); });
        collect.ToolTip = Loc.T("Legt ein Programm-Update eine Desktop-Verknüpfung neu an, obwohl das Programm schon in einer Bubble ist, wandert sie automatisch zurück in die Bubble. Andere Verknüpfungen bleiben unberührt. Wirkt nur, wenn Desktop-Originale entfernt werden.", "If a program update puts a desktop shortcut back although the program is already in a bubble, it moves back into the bubble automatically. Other shortcuts stay untouched. Only works while desktop originals are removed.");
        CollectDuplicatesCheckBox = collect;
        Check(Loc.T("Desktop-Zuordnung verwenden", "Attach to the desktop"), app.State.Settings.DesktopIntegration, value => { app.State.Settings.DesktopIntegration = value; app.Changed(true); });
        Check(Loc.T("Hintergrund weichzeichnen", "Blur the background"), app.State.Settings.Blur, value => { app.State.Settings.Blur = value; app.ApplySettings(app.State.Settings); });
        // Auto close: switch on the left, seconds stepper on the right. The stepper and "Reset colors"
        // below it share one column width, so both end and begin on the same lines.
        Grid.SetIsSharedSizeScope(root, true);
        var closing = new Grid { Margin = new Thickness(0, 4, 0, 4) }; closing.ColumnDefinitions.Add(new ColumnDefinition()); closing.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto, SharedSizeGroup = "RightControls" });
        var s = app.State.Settings;
        AutoCloseCheckBox = new CheckBox { Content = new TextBlock { Text = Loc.T("Bubble automatisch schließen", "Close bubbles automatically"), TextWrapping = TextWrapping.Wrap }, IsChecked = s.AutoCloseFolders, Margin = new Thickness(0, 0, 12, 0), VerticalAlignment = VerticalAlignment.Center };
        AutoCloseCheckBox.ToolTip = Loc.T("Schließt einen geöffneten Ordner, wenn die Maus so lange nicht auf ihm war. Mit der Maus darauf läuft keine Zeit ab.", "Closes an open folder once the mouse has been off it for that long. While the mouse is on it, no time runs.");
        var seconds = Ui.Text("", 13); seconds.Width = 52; seconds.TextWrapping = TextWrapping.NoWrap; seconds.TextAlignment = TextAlignment.Center; seconds.VerticalAlignment = VerticalAlignment.Center;
        var stepper = new DockPanel { VerticalAlignment = VerticalAlignment.Center };
        Button less = null!, more = null!;
        Button Step(string glyph, string name, int delta)
        {
            var button = Ui.IconButton(glyph, name, () => { s.AutoCloseSeconds = Math.Clamp(s.AutoCloseSeconds + delta, 1, 120); ShowSeconds(); app.ApplyAutoClose(); });
            // No focus: a focused control is scrolled into view, which made the whole page jump.
            button.Padding = new Thickness(7); button.Focusable = false; return button;
        }
        less = Step("", Loc.T("Eine Sekunde weniger", "One second less"), -1); more = Step("", Loc.T("Eine Sekunde mehr", "One second more"), 1);
        void ShowSeconds()
        {
            seconds.Text = $"{s.AutoCloseSeconds} s"; less.IsEnabled = s.AutoCloseFolders && s.AutoCloseSeconds > 1; more.IsEnabled = s.AutoCloseFolders && s.AutoCloseSeconds < 120;
            seconds.Opacity = stepper.Opacity = s.AutoCloseFolders ? 1 : .45;
            System.Windows.Automation.AutomationProperties.SetName(seconds, Loc.T($"Ordner schließen nach {s.AutoCloseSeconds} Sekunden", $"Close folders after {s.AutoCloseSeconds} seconds"));
        }
        AutoCloseCheckBox.Click += (_, _) => { s.AutoCloseFolders = AutoCloseCheckBox.IsChecked == true; ShowSeconds(); app.ApplyAutoClose(); };
        DockPanel.SetDock(less, Dock.Left); DockPanel.SetDock(more, Dock.Right);
        stepper.Children.Add(less); stepper.Children.Add(more); stepper.Children.Add(seconds); ShowSeconds();
        AutoCloseSeconds = seconds;
        closing.Children.Add(AutoCloseCheckBox); Grid.SetColumn(stepper, 1); closing.Children.Add(stepper); root.Children.Add(closing);
        var colors = new Grid { Margin = new Thickness(0, 4, 0, 0) }; colors.ColumnDefinitions.Add(new ColumnDefinition()); colors.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto, SharedSizeGroup = "RightControls" });
        LinkColorsCheckBox = new CheckBox { Content = new TextBlock { Text = Loc.T("Bubble-Farben für alle übernehmen", "Use the bubble colors for all"), TextWrapping = TextWrapping.Wrap }, IsChecked = app.State.Settings.LinkBubbleColors, Margin = new Thickness(0, 0, 12, 0), VerticalAlignment = VerticalAlignment.Center };
        LinkColorsCheckBox.ToolTip = Loc.T("Übernimmt die Farbe der ausgewählten Bubble für alle Miniaturen und Ordner. Danach gilt jede Farbänderung für alle. Die Akzentfarbe bleibt separat.", "Applies the color of the selected bubble to all miniatures and folders. From then on every color change applies to all. The accent color stays separate.");
        LinkColorsCheckBox.Click += (_, _) => { AppearancePreferences.LinkColors(app.State, selected, LinkColorsCheckBox.IsChecked == true); app.ApplyAppearance(); };
        colors.Children.Add(LinkColorsCheckBox);
        var reset = Ui.Button(Loc.T("Farben zurücksetzen", "Reset colors"), () => { CancelColorEdit(); AppearancePreferences.ResetColors(app.State); app.ApplySettings(app.State.Settings); });
        reset.Style = (Style)FindResource("ResetColorsButton");
        reset.ToolTip = Loc.T("Setzt Akzent- und alle Bubble-Farben zurück. Transparenz, Größe und Rundung bleiben erhalten.", "Resets the accent color and all bubble colors. Transparency, size and rounding stay as they are.");
        reset.Margin = new Thickness(0); reset.Padding = new Thickness(10, 7, 10, 7); reset.VerticalAlignment = VerticalAlignment.Center;
        reset.HorizontalAlignment = HorizontalAlignment.Stretch; reset.HorizontalContentAlignment = HorizontalAlignment.Center; ResetColorsButton = reset; AutoCloseStepper = stepper;
        Grid.SetColumn(reset, 1); colors.Children.Add(reset); root.Children.Add(colors);
    }
    private void AddTools(StackPanel root)
    {
        var actions = Ui.Text(Loc.T("Daten & Werkzeuge", "Data & tools"), 17, weight: FontWeights.SemiBold); actions.Margin = new Thickness(0, 20, 0, 10); root.Children.Add(actions);
        void Action(string label, Action action, string help) { var button = Ui.Button(label, action); button.ToolTip = help; button.Margin = new Thickness(0, 0, 0, 8); button.HorizontalContentAlignment = HorizontalAlignment.Left; root.Children.Add(button); }
        Action(Loc.T("Sicherung exportieren …", "Export backup …"), app.Export, Loc.T("Speichert Gruppen, Einstellungen und verwaltete Verknüpfungen als .bubbles-Datei. Programme werden nicht mitkopiert.", "Saves groups, settings and managed shortcuts as a .bubbles file. Programs are not copied."));
        Action(Loc.T("Sicherung importieren …", "Import backup …"), app.Import, Loc.T("Lädt eine Sicherung nach Rückfrage. Der bisherige Zustand wird zusätzlich gesichert.", "Loads a backup after asking. The current state is backed up as well."));
        Action(Loc.T("Doppelte Verknüpfungen vom öffentlichen Desktop entfernen …", "Remove duplicate shortcuts from the public desktop …"), app.RemoveSharedDuplicates, Loc.T("Zeigt Verknüpfungen auf dem öffentlichen Desktop, deren Programm schon in einer Bubble ist, und entfernt sie nach Bestätigung. Windows fragt dafür nach Administratorrechten.", "Shows shortcuts on the public desktop whose program is already in a bubble and removes them after confirmation. Windows asks for administrator rights."));
        Action(Loc.T("Verknüpfungen auf Desktop zurücklegen", "Put shortcuts back on the desktop"), app.RestoreAllShortcuts, Loc.T("Legt gesicherte Desktop-Verknüpfungen zusätzlich auf den Desktop. Die Einträge bleiben in ihren Gruppen. Hilfreich vor dem Entfernen der App.", "Places the saved desktop shortcuts on the desktop again. The entries stay in their groups. Useful before uninstalling the app."));
        Action(Loc.T("Programmordner öffnen", "Open program folder"), () => { try { Process.Start(new ProcessStartInfo(AppContext.BaseDirectory) { UseShellExecute = true }); } catch (Exception ex) { Ui.Error(ex); } }, Loc.T("Öffnet den Ordner mit DesktopBubbles.exe.", "Opens the folder containing DesktopBubbles.exe."));
        Action(Loc.T("Datenordner öffnen", "Open data folder"), () => { try { Process.Start(new ProcessStartInfo(app.DataDirectory) { UseShellExecute = true }); } catch (Exception ex) { Ui.Error(ex); } }, Loc.T("Öffnet den tatsächlich verwendeten Speicher für Gruppen, Einstellungen und interne Verknüpfungen: ", "Opens the storage actually used for groups, settings and internal shortcuts: ") + app.DataDirectory);
        Action(Loc.T("Desktop-Bubbles neu verbinden", "Reconnect desktop bubbles"), app.Reconnect, Loc.T("Baut die Desktop-Fenster neu auf, zum Beispiel nach einem Explorer-Neustart. Inhalte und Positionen bleiben erhalten.", "Rebuilds the desktop windows, for example after an Explorer restart. Contents and positions stay as they are."));
        Action(Loc.T("Diagnosebericht speichern", "Save diagnostic report"), async () => { try { await Diagnostics.Measure(app); } catch (Exception ex) { Ui.Error(ex); } }, Loc.T("Misst diesen Prozess zehn Sekunden lang und speichert einen lokalen Bericht. Es wird nichts hochgeladen.", "Measures this process for ten seconds and saves a local report. Nothing is uploaded."));
    }
}
