using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using DesktopBubbles.Core;

namespace DesktopBubbles;

internal static class SmokeTests
{
    public static BubbleState CreateState()
    {
        var work = System.Windows.Forms.Screen.PrimaryScreen!.WorkingArea;
        return new BubbleState
        {
            Settings = new BubbleSettings { Theme = "Light", Language = "de" },
            Groups =
            [
                new BubbleGroup { Name = "Werkzeuge", X = work.Right - 350, Y = work.Top + 150, Items =
                [Targets.Create(Path.Combine(Environment.SystemDirectory, "notepad.exe"), "Editor"),
                 Targets.Create(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"), "Explorer"),
                 Targets.Create(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "Windows"),
                 Targets.Create("https://learn.microsoft.com", "Microsoft Learn")] },
                new BubbleGroup { Name = "Meine Projekte", X = work.Right - 220, Y = work.Top + 150 }
            ]
        };
    }
    [System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint = "SendMessageW")] private static extern nint TraySend(nint window, int message, nint wParam, nint lParam);
    public static async Task Run(App app, bool appearanceOnly = false)
    {
        var checks = new List<object>();
        void Check(string name, bool pass, string? note = null)
        {
            checks.Add(new { Name = name, Passed = pass, Note = note });
            if (!pass) throw new InvalidOperationException("Smoke: " + name + " " + note);
        }
        await Task.Delay(1200);
        Check("Zwei Desktop-Gruppen erzeugt", app.Bubbles.Count == 2);
        Check("Originalicon geladen", await app.Icons.Get(app.State.Groups[0].Items[0].Target) is not null);
        Check("Gelöschtes Ziel erkannt", !Targets.Exists(Path.Combine(app.DataDirectory, "missing.exe")));
        // Tray head: WinForms raises Click before MouseUp, so the update button must act on the press,
        // or a click on it would only start a new check (bug until 26.12.05.2).
        using (var trayMenu = TrayMenu.Create())
        {
            var head = new VersionItem("0.0.0") { Font = trayMenu.Font }; trayMenu.Items.Add(head);
            string? opened = null; int headClicks = 0; bool? pressedOnClick = null;
            head.OpenPage = page => opened = page;
            head.Click += (_, _) => headClicks++;
            trayMenu.ItemClicked += (_, e) => pressedOnClick = head.ButtonPressed;
            trayMenu.Closing += (_, e) => e.Cancel = e.CloseReason == System.Windows.Forms.ToolStripDropDownCloseReason.ItemClicked;
            trayMenu.Show(new System.Drawing.Point(40, 40));
            head.ShowUpdate("https://example.invalid/release");
            void Press(System.Drawing.Point p)
            {
                var at = (nint)((p.Y << 16) | (p.X & 0xFFFF));
                TraySend(trayMenu.Handle, 0x0200, 0, at); TraySend(trayMenu.Handle, 0x0201, 1, at); TraySend(trayMenu.Handle, 0x0202, 0, at);
            }
            var button = head.UpdateButtonBounds;
            Press(new System.Drawing.Point(head.Bounds.Left + button.Left + button.Width / 2, head.Bounds.Top + button.Top + button.Height / 2));
            Check("Tray: Update-Knopf öffnet die Release-Seite statt neu zu suchen", opened == "https://example.invalid/release" && headClicks == 0 && pressedOnClick == true, $"geöffnet={opened ?? "-"}, Suche={headClicks}, Knopf beim Klick={pressedOnClick}");
            opened = null; pressedOnClick = null;
            Press(new System.Drawing.Point(head.Bounds.Left + 60, head.Bounds.Top + head.Height / 2));
            Check("Tray: Klick auf die Versionszeile sucht weiter nach Updates", opened is null && headClicks == 1 && pressedOnClick == false, $"geöffnet={opened ?? "-"}, Suche={headClicks}, Knopf beim Klick={pressedOnClick}");
            trayMenu.Hide();
        }
        // Exercise exactly the user's failing path, including Explorer's
        // asynchronous MinimizeAll, rather than moving into a pre-existing gap.
        if (!appearanceOnly)
        {
            app.ShowSettings();
            try
            {
                await app.ShowDesktopAsync(app.State.Groups[0]);
                await Task.Delay(800);
                var located = app.Bubbles[0];
                var bounds = Native.Bounds(located);
                var hit = Native.WindowFromPoint(new Native.Point { X = (int)(bounds.X + bounds.Width / 2), Y = (int)(bounds.Y + 38) });
                Check("Bubble finden: sichtbar nach tatsächlichem Desktop-Anzeigen", Native.IsWindowVisible(Native.Handle(located)) && !Native.IsIconic(Native.Handle(located)));
                Check("Bubble finden: Klickfläche in der Bildschirmmitte", hit == Native.Handle(located), $"Bubble=0x{Native.Handle(located):X}, Treffer=0x{hit:X}");
                Check("Eigenständiges Fenster statt unsichtbarem Explorer-Kind", ((long)Native.GetWindowLongPtr(Native.Handle(located), Native.GwlStyle) & Native.WsChild) == 0);
                Check("Bubble ohne Topmost-Stil", ((long)Native.GetWindowLongPtr(Native.Handle(located), Native.GwlExStyle) & 8) == 0);
                Check("Desktop-Zuordnung nach Desktop-Anzeigen erhalten", Native.GetWindow(Native.Handle(located), 4) == Native.GetShellWindow());
                app.ShowSettings(); await Task.Delay(250);
                var coveringWindow = System.Windows.Application.Current.Windows.OfType<SettingsWindow>().Single();
                Native.Position(coveringWindow, bounds.X - 200, bounds.Y - 100);
                Native.SetWindowPos(Native.Handle(coveringWindow), 0, 0, 0, 0, 0, Native.NoMove | Native.NoSize | Native.NoActivate);
                await Task.Delay(150);
                var coveredHit = Native.WindowFromPoint(new Native.Point { X = (int)(bounds.X + bounds.Width / 2), Y = (int)(bounds.Y + 38) });
                Check("Normales Verwaltungsfenster überdeckt die Desktop-Bubble", coveredHit == Native.Handle(coveringWindow));
                // Windows animates the close; poll for up to 1.5 s instead of one fixed delay.
                coveringWindow.Close();
                nint uncoveredHit = 0;
                for (int attempt = 0; attempt < 10 && uncoveredHit != Native.Handle(located); attempt++)
                {
                    await Task.Delay(150);
                    uncoveredHit = Native.WindowFromPoint(new Native.Point { X = (int)(bounds.X + bounds.Width / 2), Y = (int)(bounds.Y + 38) });
                }
                Check("Bubble nach Schließen des überdeckenden Fensters erreichbar", uncoveredHit == Native.Handle(located), $"Bubble=0x{Native.Handle(located):X}, Treffer=0x{uncoveredHit:X}");
            }
            finally
            {
                object? restoreShell = null;
                try { restoreShell = Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application")!); ((dynamic)restoreShell!).UndoMinimizeAll(); }
                finally { if (restoreShell is not null) Marshal.FinalReleaseComObject(restoreShell); }
                await Task.Delay(250);
            }
        }
        var desktopPoint = appearanceOnly ? null : FindExposedDesktop();
        if (desktopPoint is { } point)
        {
            var bubble = app.Bubbles[0]; bubble.Group.X = point.X; bubble.Group.Y = point.Y; bubble.RestorePosition();
            await Task.Delay(400);
            var bounds = Native.Bounds(bubble);
            var hit = Native.WindowFromPoint(new Native.Point { X = (int)(bounds.X + bounds.Width / 2), Y = (int)(bounds.Y + 38) });
            Check("Desktop-Bubble ist tatsächlich mit der Maus erreichbar", hit == Native.Handle(bubble), $"Bubble=0x{Native.Handle(bubble):X}, Treffer=0x{hit:X}");
        }
        foreach (var b in app.Bubbles)
        {
            long ex = (long)Native.GetWindowLongPtr(Native.Handle(b), Native.GwlExStyle);
            Check("Gruppen ohne Taskbar/Alt-Tab-Stil", (ex & Native.WsExToolWindow) != 0 && (ex & Native.WsExAppWindow) == 0);
            Check("Gruppen ohne Aktivierung", (ex & Native.WsExNoActivate) != 0);
        }
        var position = Native.Bounds(app.Bubbles[0]);
        Native.Position(app.Bubbles[0], position.X + 24, position.Y + 20);
        var moved = Native.Bounds(app.Bubbles[0]);
        Check("Physische Positionierung", Math.Abs(moved.X - position.X - 24) <= 1 && Math.Abs(moved.Y - position.Y - 20) <= 1);
        app.Bubbles[0].RestorePosition();
        app.ShowSettings(); await Task.Delay(400);
        var settings = System.Windows.Application.Current.Windows.OfType<SettingsWindow>().Single();
        SaveImage(settings, Path.Combine(app.DataDirectory, "settings-light.png"));
        await Task.Delay(1200);
        Check("Tracking startet beim Öffnen nicht automatisch", settings.Measurement.SampleCount == 0 && !settings.Measurement.IsSampling && !settings.Measurement.IsTracking && System.Windows.Automation.AutomationProperties.GetName(settings.Measurement.TrackingButton) == "Tracking starten" && !settings.Measurement.IsOpen);
        settings.Measurement.TrackingButton.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); for (int wait = 0; wait < 30 && settings.Measurement.SampleCount < 1; wait++) await Task.Delay(100);
        Check("Tracking starten sammelt echte Prozessintervalle", settings.Measurement.SampleCount >= 1 && settings.Measurement.IsSampling && System.Windows.Automation.AutomationProperties.GetName(settings.Measurement.TrackingButton) == "Tracking stoppen");
        settings.Measurement.Toggle(); int samples = settings.Measurement.SampleCount; await Task.Delay(1100);
        Check("Tracking stoppen hält Werte fest und beendet Timer", settings.Measurement.SampleCount == samples && !settings.Measurement.IsSampling && !settings.Measurement.IsTracking);
        settings.Measurement.Toggle();
        Check("Erneuter Tracking-Start beginnt eine neue Messung", settings.Measurement.SampleCount == 0 && settings.Measurement.IsSampling);
        settings.Measurement.Fold(true, instant: true); await Task.Delay(2600); SaveImage(settings, Path.Combine(app.DataDirectory, "measurement-open.png"));
        Check("Ausgeklappte Messleiste zeigt Start/Stopp vollständig links vom Tacho", settings.Measurement.IsOpen && settings.Measurement.TrackingButton.TranslatePoint(new Point(), settings.Measurement.Expander).X + settings.Measurement.TrackingButton.ActualWidth <= 1);
        settings.Measurement.Fold(false, instant: true);
        string originalColor = AppearancePreferences.Color(app.State.Settings, app.State.Groups[0]);
        app.RequestSave(); app.Flush();
        // A short window, so the picker really has to make room.
        settings.Height = 560; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        var boundsBeforePicker = Native.Bounds(settings);
        Check("Farbknopf vorhanden", settings.ColorButton is not null, $"Bereich={settings.Scope}, Fenster={System.Windows.Application.Current.Windows.OfType<SettingsWindow>().Count()}, gleich={ReferenceEquals(settings, System.Windows.Application.Current.Windows.OfType<SettingsWindow>().LastOrDefault())}, sichtbar={settings.IsVisible}, Picker={settings.Picker is not null}");
        settings.ColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(800);
        var picker = settings.Picker!;
        var pickerScroll = Descendants(settings).OfType<System.Windows.Controls.ScrollViewer>().Single(s => ReferenceEquals(s.Content, picker));
        var pillFill = ((System.Windows.Controls.Border)((FrameworkElement)settings.ColorButton.Parent).Parent).Background as SolidColorBrush;
        Check("Farbwähler bekommt Platz durch ein höheres Fenster", Native.Bounds(settings).Height > boundsBeforePicker.Height, $"vorher={boundsBeforePicker.Height}, jetzt={Native.Bounds(settings).Height}");
        Check("Farbwähler: Fenster wächst, bis er ganz sichtbar ist, und die ganze Pille wird grün", pickerScroll.ScrollableHeight <= 1 && pillFill is { } green && Math.Abs(green.Color.R - 0x08) + Math.Abs(green.Color.G - 0x7F) + Math.Abs(green.Color.B - 0x4B) <= 3, $"Rest={pickerScroll.ScrollableHeight:0.#}, Pille={pillFill?.Color}");
        SaveImage(settings, Path.Combine(app.DataDirectory, "color-picker-light.png"));
        var hexCorner = picker.HexInput.TranslatePoint(new Point(picker.HexInput.ActualWidth, picker.HexInput.ActualHeight), settings);
        Check("Farbauswahl sitzt im Verwaltungsfenster und verdeckt die anderen Regler", Window.GetWindow(picker) == settings && !settings.TransparencySlider!.IsVisible && !settings.SizeSlider!.IsVisible && !settings.RoundingSlider!.IsVisible && (string)settings.ColorButton.Content == "Anwenden");
        Check("Farbwähler: HEX-Feld trägt die Farbe, rechts Pipette und X statt Abbrechen", picker.HexInput.Background is SolidColorBrush hexFill && hexFill.Color == Ui.Brush(picker.SelectedHex).Color && picker.Eyedropper.IsVisible && picker.CloseButton.IsVisible && picker.CloseButton.TranslatePoint(new Point(), picker.HexInput).X > 0 && !Descendants(picker).OfType<System.Windows.Controls.Button>().Any(b => b.Content is string label && label == "Abbrechen"));
        Check("Farbkreis und HEX-Eingabe bleiben innerhalb der Ansicht", picker.Wheel.ActualWidth >= 140 && hexCorner.X < settings.ActualWidth - 15 && hexCorner.Y < settings.ActualHeight - 86);
        picker.HexInput.Text = "#GGGGGG"; settings.ColorButton.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        Check("Ungültige HEX-Eingabe deaktiviert Übernahme und erhält den Entwurf", !settings.ColorButton.IsEnabled && settings.Picker is not null && AppearancePreferences.Color(app.State.Settings, app.State.Groups[0]) == originalColor);
        picker.HexInput.Text = "#FFFFFF"; Check("Farbkreis unterstützt Weiß", picker.Wheel.Saturation < .001 && picker.Brightness.Value == 1);
        picker.HexInput.Text = "#FF0000"; picker.Saturation.Value = 0;
        Check("Sättigungsregler und Farbkreis bleiben synchron", picker.HexInput.Text == "#FFFFFF" && picker.Wheel.Saturation == 0);
        picker.Brightness.Value = 0; Check("Helligkeit erlaubt Schwarz", picker.HexInput.Text == "#000000");
        picker.HexInput.Text = "#12A3F0"; app.Flush();
        var savedColorState = StateStore.Read(app.Store.Path);
        Check("Eine Farb-Vorschau verändert weder Modell noch gespeicherte Farbe", AppearancePreferences.Color(app.State.Settings, app.State.Groups[0]) == originalColor && AppearancePreferences.Color(savedColorState.Settings, savedColorState.Groups[0]) == originalColor);
        SaveImage(settings, Path.Combine(app.DataDirectory, "color-editor-draft.png"));
        settings.ColorButton.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        Check("Eine freie Farbe gilt gemeinsam für Miniatur und Ordner", app.State.Groups[0].Color == "#12A3F0" && app.State.Groups[0].WindowColor == "#12A3F0");
        await Task.Delay(700); var boundsAfterPicker = Native.Bounds(settings);
        Check("Nach dem Farbwähler gleitet das Fenster auf Größe und Platz von vorher zurück", Math.Abs(boundsAfterPicker.X - boundsBeforePicker.X) <= 1 && Math.Abs(boundsAfterPicker.Y - boundsBeforePicker.Y) <= 1 && Math.Abs(boundsAfterPicker.Width - boundsBeforePicker.Width) <= 1 && Math.Abs(boundsAfterPicker.Height - boundsBeforePicker.Height) <= 1, $"vorher={boundsBeforePicker}, nachher={boundsAfterPicker}");
        settings.Height = 760; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Anwenden bringt das normale Layout ohne Regleränderung zurück", settings.Picker is null && settings.TransparencySlider!.IsVisible && settings.SizeSlider!.IsVisible && settings.RoundingSlider!.IsVisible && app.State.Settings.Opacity == .35 && app.State.Settings.MiniatureSize == 76 && (string)settings.ColorButton.Content == "Ändern");
        settings.OpenPickerForTest(); await Task.Delay(100); settings.Picker!.HexInput.Text = "#FF0000";
        var escape = new System.Windows.Input.KeyEventArgs(System.Windows.Input.Keyboard.PrimaryDevice, PresentationSource.FromVisual(settings)!, 0, System.Windows.Input.Key.Escape) { RoutedEvent = System.Windows.Input.Keyboard.PreviewKeyDownEvent }; settings.RaiseEvent(escape);
        Check("Esc verwirft nur den Farbentwurf und lässt die Verwaltung geöffnet", settings.Picker is null && settings.IsVisible && app.State.Groups[0].Color == "#12A3F0");
        settings.OpenPickerForTest(); await Task.Delay(100); settings.Picker!.HexInput.Text = "#00FF00"; settings.Picker.CloseButton.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        Check("X im Farbwähler verwirft den Entwurf wie Abbrechen", settings.Picker is null && app.State.Groups[0].Color == "#12A3F0");
        app.State.Groups[0].Color = null; app.ApplyAppearance();
        Check("Verwaltung verwendet feste dezente Ecken statt eigenem Rundungsregler", app.State.Settings.AppCornerRadius == Ui.AppRadius && !settings.AllowsTransparency);
        var gear = Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Einstellungen");
        Check("Zahnrad ist eine Form mit Luft und wird nirgends abgeschnitten", gear.Content is System.Windows.Shapes.Path gearShape && System.Windows.Controls.Primitives.LayoutInformation.GetLayoutClip(gearShape) is null && gearShape.ActualWidth * 1.2 <= gear.ActualWidth && gearShape.ActualHeight * 1.2 <= gear.ActualHeight);
        gear.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(100);
        Check("Zahnrad zeigt App-Darstellung und allgemeine Checkboxen", settings.Scope == AppearanceScope.App && Descendants(settings).OfType<System.Windows.Controls.CheckBox>().Count() == 7);
        var modeCombo = Descendants(settings).OfType<System.Windows.Controls.ComboBox>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Farbmodus der Anwendung");
        Check("Modusfarbe sitzt als runder Kreis links neben dem Farbmodus", settings.ModeColorButton!.TranslatePoint(new Point(settings.ModeColorButton.ActualWidth, 0), modeCombo).X <= 0);
        // Farbmodus opens like Glas: one piece, the list hangs flush under the pill, as wide as it.
        var modePillBorder = (System.Windows.Controls.Border)((FrameworkElement)settings.ModeColorButton.Parent).Parent;
        modeCombo.IsDropDownOpen = true; await Task.Delay(700);
        var modeDrop = (System.Windows.Controls.Border)modeCombo.Template.FindName("Drop", modeCombo);
        var pillBottom = modePillBorder.PointToScreen(new Point(0, modePillBorder.ActualHeight)); var dropTop = modeDrop.PointToScreen(new Point());
        Check("Farbmodus-Menü wächst verbunden aus der Pille (unten eckig, bündig, gleich breit)", modePillBorder.CornerRadius.BottomLeft == 0 && Math.Abs(dropTop.Y - pillBottom.Y) <= 2 && Math.Abs(dropTop.X - pillBottom.X) <= 1 && Math.Abs(modeDrop.ActualWidth - modePillBorder.ActualWidth) <= 1, $"Abstand={dropTop.Y - pillBottom.Y:0.0}, x={dropTop.X - pillBottom.X:0.0}");
        modeCombo.IsDropDownOpen = false; await Task.Delay(600);
        Check("Farbmodus-Pille ist nach dem Einfahren wieder rund", modePillBorder.CornerRadius.BottomLeft > 0);
        Check("Farbmodus steht weiter rechts (etwa ab der Seitenmitte)", modePillBorder.TranslatePoint(new Point(), settings.PageBody!).X >= 190, $"x={modePillBorder.TranslatePoint(new Point(), settings.PageBody!).X:0}");
        var generalBoxes = Descendants(settings).OfType<System.Windows.Controls.CheckBox>().ToList();
        Check("Einstellungen: erst App-Farbe und Farbmodus, dann Allgemein (Windows-Start oben, Bubble-Farben zuletzt), dann Transparenz", generalBoxes.First().Content is System.Windows.Controls.TextBlock { Text: "Mit Windows starten" } && ReferenceEquals(generalBoxes.Last(), settings.LinkColorsCheckBox) && settings.ColorButton!.TranslatePoint(new Point(), settings).Y < generalBoxes.First().TranslatePoint(new Point(), settings).Y && settings.TransparencySlider!.TranslatePoint(new Point(), settings).Y > settings.LinkColorsCheckBox!.TranslatePoint(new Point(), settings).Y);
        // Language: the switch shows the target language (British flag, "English" in the German UI);
        // a click glides the knob across, then switches the whole window and saves the choice.
        Check("Sprachschalter zeigt im deutschen UI die Zielsprache English", System.Windows.Automation.AutomationProperties.GetName(settings.LanguageSwitch!) == "Switch to English" && Descendants(settings.LanguageSwitch!).OfType<System.Windows.Controls.TextBlock>().Any(text => text.Text == "English"));
        settings.LanguageSwitch!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(1000);
        SaveImage(settings, Path.Combine(app.DataDirectory, "app-settings-english.png"));
        Check("Sprachschalter stellt die Verwaltung auf Englisch um und merkt es sich", Loc.English && app.State.Settings.Language == "en" && Descendants(settings).OfType<System.Windows.Controls.TextBlock>().Any(text => text.Text == "Settings") && (string)settings.ColorButton!.Content == "Change" && Descendants(settings).OfType<System.Windows.Controls.Button>().Any(b => b.Content is string label && label == "New") && settings.Title.Contains("mode"));
        Check("Im englischen UI zeigt der Schalter Deutsch", System.Windows.Automation.AutomationProperties.GetName(settings.LanguageSwitch!) == "Auf Deutsch umstellen");
        settings.LanguageSwitch!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(1000);
        Check("Sprachschalter stellt alles wieder auf Deutsch", !Loc.English && app.State.Settings.Language == "de" && (string)settings.ColorButton!.Content == "Ändern" && Descendants(settings).OfType<System.Windows.Controls.TextBlock>().Any(text => text.Text == "Einstellungen"));        Check("Einsammeln neu angelegter Verknüpfungen ist standardmäßig an", settings.CollectDuplicatesCheckBox?.IsChecked == true);
        // Auto close sits second to last, right above the shared bubble colors; its seconds on the right.
        var linkOrigin = settings.LinkColorsCheckBox!.TranslatePoint(new Point(), settings); var autoOrigin = settings.AutoCloseCheckBox!.TranslatePoint(new Point(), settings);
        Check("„Bubble automatisch schließen“ steht direkt über der Farbkopplung, Sekunden rechts daneben, standardmäßig aus",
            autoOrigin.Y < linkOrigin.Y && Math.Abs(autoOrigin.X - linkOrigin.X) < 1 && settings.AutoCloseCheckBox.IsChecked == false
            && settings.AutoCloseSeconds!.Text == "5 s" && settings.AutoCloseSeconds.TranslatePoint(new Point(), settings).X > autoOrigin.X + 150);
        var stepperLeft = settings.AutoCloseStepper!.TranslatePoint(new Point(), settings); var resetLeft = settings.ResetColorsButton!.TranslatePoint(new Point(), settings);
        Check("„Farben zurücksetzen“ ist genau so breit wie der Sekunden-Regler darüber", Math.Abs(stepperLeft.X - resetLeft.X) < 1 && Math.Abs(settings.AutoCloseStepper.ActualWidth - settings.ResetColorsButton.ActualWidth) < 1, $"Regler={settings.AutoCloseStepper.ActualWidth:0}, Knopf={settings.ResetColorsButton.ActualWidth:0}");
        // Transparency in the settings: a full-width line; its value shows right of the title only while it moves.
        var appSlider = settings.TransparencySlider!; var shownValue = settings.TransparencyValue!;
        double titleHeight = ((FrameworkElement)shownValue.Parent).ActualHeight, sliderWidth = appSlider.ActualWidth;
        Check("Transparenz in den Einstellungen: durchgehende Linie, Prozent zunächst unsichtbar", shownValue.Opacity == 0 && sliderWidth > ((FrameworkElement)appSlider.Parent).ActualWidth - 1, $"Regler={sliderWidth:0}");
        appSlider.Value += 1; await Task.Delay(250);
        Check("Beim Verschieben erscheint die Prozentzahl rechts neben „Transparenz“, ohne dass sich etwas verschiebt", !SettingsMotion.Enabled(app) || shownValue.Opacity > .9 && shownValue.Text.EndsWith("%") && Math.Abs(((FrameworkElement)shownValue.Parent).ActualHeight - titleHeight) < .5 && Math.Abs(appSlider.ActualWidth - sliderWidth) < .5);
        await Task.Delay(1600);
        Check("Nach dem Loslassen blendet die Prozentzahl wieder aus", shownValue.Opacity < .05, $"Deckkraft={shownValue.Opacity:0.00}");
        appSlider.Value -= 1;
        Check("Einstellungen verbergen die Ansichtsreiter", !Descendants(settings).OfType<System.Windows.Controls.Button>().Any(b => b.Content is string text && text is "Miniatur" or "Ordner"));
        var back = Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Zurück zur Miniaturansicht");
        back.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Zurück führt zur Miniatur mit beiden Ansichtsreitern", settings.Scope == AppearanceScope.Bubbles && Descendants(settings).OfType<System.Windows.Controls.Button>().Count(b => b.Content is string text && text is "Miniatur" or "Ordner") == 2);
        gear.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        gear.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Erneuter Zahnrad-Klick verlässt die Einstellungen", settings.Scope == AppearanceScope.Bubbles);
        gear.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        var theme = Descendants(settings).OfType<System.Windows.Controls.ComboBox>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Farbmodus der Anwendung");
        theme.SelectedIndex = 1; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Farbmodus neben App-Farbe schaltet die Anwendung dunkel", app.State.Settings.Theme == "Dark" && Ui.Dark);
        {
            static string Stops(Brush brush) => brush is LinearGradientBrush g ? string.Join(",", g.GradientStops.Select(s => s.Color.ToString())) : brush.ToString();
            string accentBefore = app.State.Settings.AppColor, glassBefore = Stops(Ui.AppGlass(app.State.Settings));
            app.State.Settings.AppColor = "#FF730F"; string glassOrange = Stops(Ui.AppGlass(app.State.Settings)); app.State.Settings.AppColor = accentBefore;
            Check("Akzentfarbe färbt den App-Hintergrund nicht ein", glassBefore == glassOrange);
            settings.OpenPickerForTest(); settings.Picker!.HexInput.Text = "#FF730F"; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
            Check("Akzentfarbe zeigt ihren Entwurf live an Reglern, ohne zu speichern", Ui.Resource("Accent").Color == Ui.Brush("#FF730F").Color && app.State.Settings.AppColor == accentBefore && Stops(Ui.AppGlass(app.State.Settings)) == glassBefore);
            settings.CancelColorEdit(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
            Check("Abbrechen stellt die Akzentfarbe wieder her", Ui.Resource("Accent").Color == Ui.Brush(accentBefore).Color);
        }
        string modeAppColor = app.State.Settings.AppColor;
        settings.ModeColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        settings.Picker!.HexInput.Text = "#102A43"; app.Flush();
        Check("Modusfarbe zeigt einen Entwurf ohne gespeicherte Änderung", settings.Picker is not null && app.State.Settings.DarkModeColor is null && StateStore.Read(app.Store.Path).Settings.DarkModeColor is null && Ui.Resource("Surface").Color == Ui.Brush("#102A43").Color);
        SaveImage(settings, Path.Combine(app.DataDirectory, "mode-color-draft.png")); settings.CancelColorEdit();
        Check("Abbrechen stellt die dunkle Standardpalette wieder her", Ui.Resource("Surface").Color == Ui.Brush("#202023").Color && app.State.Settings.DarkModeColor is null);
        settings.ModeColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        settings.Picker!.HexInput.Text = "invalid";
        var modeApply = Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => b.Content is string text && text == "Anwenden");
        Check("Ungültige Modusfarbe verhindert Anwenden", !modeApply.IsEnabled);
        settings.Picker.HexInput.Text = "#FFF0D0";
        Check("Modus-Vorschau aktualisiert Editorfläche und Text gemeinsam", ((System.Windows.Media.SolidColorBrush)((System.Windows.Controls.Border)settings.Picker.Content).Background).Color == Ui.Resource("ControlFill").Color && Ui.Resource("Ink").Color == System.Windows.Media.Colors.Black);
        settings.Picker.HexInput.Text = "#16324F"; modeApply.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); app.Flush();
        Check("Dunkle Modusfarbe färbt Steuerelemente und bleibt von App-Farbe und Hell getrennt", app.State.Settings.DarkModeColor == "#16324F" && app.State.Settings.LightModeColor is null && app.State.Settings.AppColor == modeAppColor && Ui.Resource("ControlFill").Color != Ui.Brush("#2C2C30").Color && StateStore.Read(app.Store.Path).Settings.DarkModeColor == "#16324F");
        SaveImage(settings, Path.Combine(app.DataDirectory, "mode-color-dark.png"));
        theme = Descendants(settings).OfType<System.Windows.Controls.ComboBox>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Farbmodus der Anwendung");
        theme.SelectedIndex = 0; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        settings.ModeColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        settings.Picker!.HexInput.Text = "#FFE8D6";
        Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => b.Content is string text && text == "Anwenden").RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Helle Modusfarbe wird separat übernommen", app.State.Settings.LightModeColor == "#FFE8D6" && app.State.Settings.DarkModeColor == "#16324F" && Ui.Resource("Surface").Color == Ui.Brush("#FFE8D6").Color);
        SaveImage(settings, Path.Combine(app.DataDirectory, "mode-color-light.png"));
        theme = Descendants(settings).OfType<System.Windows.Controls.ComboBox>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Farbmodus der Anwendung");
        theme.SelectedIndex = 2; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Windows-Standard verwendet das aktive Farbprofil", Ui.Resource("Surface").Color == Ui.Brush(Ui.Dark ? "#16324F" : "#FFE8D6").Color);
        settings.ModeColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        settings.Picker!.ColorOpacity!.Value = .4;
        Check("Deckkraft-Vorschau verändert Hintergrund-Alpha ohne Speichern oder Abdunkeln", Ui.Resource("ControlFill").Color.A == 102 && settings.Picker.SelectedHex == (Ui.Dark ? "#16324F" : "#FFE8D6") && app.State.Settings.LightModeOpacity == 1 && app.State.Settings.DarkModeOpacity == 1);
        settings.CancelColorEdit(); Check("Deckkraft-Abbrechen stellt die bisherige Palette wieder her", Ui.Resource("ControlFill").Color.A == 255);
        bool opacityDark = Ui.Dark; settings.ModeColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); settings.Picker!.ColorOpacity!.Value = .4;
        SaveImage(settings, Path.Combine(app.DataDirectory, "mode-opacity-editor.png"));
        settings.ApplyColorEdit(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); app.Flush();
        Check("Deckkraft-Anwenden speichert ausschließlich das aktive Modusprofil", opacityDark ? app.State.Settings.DarkModeOpacity == .4 && app.State.Settings.LightModeOpacity == 1 && StateStore.Read(app.Store.Path).Settings.DarkModeOpacity == .4 : app.State.Settings.LightModeOpacity == .4 && app.State.Settings.DarkModeOpacity == 1 && StateStore.Read(app.Store.Path).Settings.LightModeOpacity == .4);
        app.State.Settings.LightModeOpacity = app.State.Settings.DarkModeOpacity = 1; app.ApplySettings(app.State.Settings); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        theme = Descendants(settings).OfType<System.Windows.Controls.ComboBox>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Farbmodus der Anwendung");
        theme.SelectedIndex = 0; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        var originalAppOpacity = app.State.Settings.AppOpacity;
        settings.TransparencySlider!.Value = 72;
        Check("Zahnrad-Transparenz verändert nur die Anwendung", Math.Abs(app.State.Settings.AppOpacity - .28) < .001 && app.State.Settings.Opacity == .35 && app.State.Groups[0].Opacity is null);
        Check("Einstellungen ohne Ordner-Vorschau oder Rundungsregler", settings.RoundingSlider is null && !Descendants(settings).OfType<System.Windows.Controls.Border>().Any(b => b.Name == "AppearancePreview"));
        var inspector = Descendants(settings).OfType<System.Windows.Controls.ScrollViewer>().First(s => s.ScrollableHeight > 0);
        inspector.ScrollToEnd(); await Task.Delay(250); // The thumb follows on the next frame.
        var newButton = Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => b.Content is string label && label == "Neu");
        double lineEnd = settings.Divider.TranslatePoint(new Point(0, settings.Divider.ActualHeight), settings).Y, newEnd = newButton.TranslatePoint(new Point(0, newButton.ActualHeight), settings).Y;
        Check("Trennstrich hängt im Fenster und endet auf Höhe der Unterkante von Neu", VisualTreeHelper.GetParent(settings.Divider) is not null && settings.Divider.ActualHeight > 300 && Math.Abs(lineEnd - newEnd) < 1.5, $"Strich={lineEnd:0.#}, Neu={newEnd:0.#}");
        var thumb = settings.Divider.Thumb; var thumbBottom = thumb.TranslatePoint(new Point(0, thumb.ActualHeight), inspector).Y;
        Check("Scrollbar läuft auf dem Trennstrich bis zu den Werkzeugen", inspector.VerticalOffset > 0 && inspector.VerticalScrollBarVisibility == System.Windows.Controls.ScrollBarVisibility.Hidden && ReferenceEquals(settings.Divider.Active, inspector) && thumb.ActualWidth <= 4 && Math.Abs(thumbBottom - inspector.ViewportHeight) < 2, $"Griffende={thumbBottom:0.#}, Sichtbereich={inspector.ViewportHeight:0.#}");
        inspector.ScrollToHome(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        SaveImage(settings, Path.Combine(app.DataDirectory, "app-settings.png"));
        app.State.Settings.AppOpacity = originalAppOpacity; app.ApplyAppearance();
        gear = Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == "Einstellungen");
        var tracking = settings.Measurement.TrackingButton;
        var gearPosition = gear.TranslatePoint(new Point(), settings); var trackingPosition = tracking.TranslatePoint(new Point(), settings);
        Check("Einstellungen stehen unten rechts neben Tracking", gearPosition.X > trackingPosition.X + tracking.ActualWidth && Math.Abs(gearPosition.Y + gear.ActualHeight / 2 - trackingPosition.Y - tracking.ActualHeight / 2) < 1);
        string appColor = app.State.Settings.AppColor;
        app.State.Groups[0].Color = "#12A3F0"; app.State.Groups[1].Color = "#FFAA00"; app.ApplyAppearance();
        settings.LinkColorsCheckBox!.IsChecked = true;
        settings.LinkColorsCheckBox.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Primitives.ButtonBase.ClickEvent));
        Check("Farbkopplung übernimmt die ausgewählte Bubble für alle und hält die App separat", app.State.Settings.LinkBubbleColors && app.State.Groups.All(g => AppearancePreferences.Color(app.State.Settings, g) == "#12A3F0") && app.State.Settings.AppColor == appColor);
        settings.SelectScope(AppearanceScope.Bubbles); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); settings.OpenPickerForTest(); await Task.Delay(100);
        settings.Picker!.HexInput.Text = "#00AA99"; settings.ColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        Check("Gekoppelte Farbauswahl erreicht auch andere Bubbles", app.State.Groups.All(g => AppearancePreferences.Color(app.State.Settings, g) == "#00AA99"));
        settings.SelectScope(AppearanceScope.App); settings.LinkColorsCheckBox!.IsChecked = false;
        settings.LinkColorsCheckBox.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Primitives.ButtonBase.ClickEvent));
        settings.SelectScope(AppearanceScope.Bubbles); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); settings.OpenPickerForTest(); await Task.Delay(100);
        settings.Picker!.HexInput.Text = "#FF0000"; settings.ColorButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        Check("Ohne Kopplung bleibt eine neue Farbe auf die gewählte Bubble begrenzt", AppearancePreferences.Color(app.State.Settings, app.State.Groups[0]) == "#FF0000" && AppearancePreferences.Color(app.State.Settings, app.State.Groups[1]) == "#00AA99");
        settings.SelectScope(AppearanceScope.App); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Descendants(settings).OfType<System.Windows.Controls.Button>().Single(b => b.Content is string text && text == "Farben zurücksetzen").RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        settings.SelectScope(AppearanceScope.Bubbles); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Miniatur enthält genau eine Glaswahl zwischen Farbe und Vorschau", settings.GlassSelector is not null && Descendants(settings).OfType<System.Windows.Controls.ComboBox>().Count() == 1);
        settings.GlassSelector!.IsDropDownOpen = true; await Task.Delay(90); var glassDrop = (System.Windows.Controls.Border)settings.GlassSelector.Template.FindName("Drop", settings.GlassSelector);
        var glassPopup = (System.Windows.Controls.Primitives.Popup)settings.GlassSelector.Template.FindName("PART_Popup", settings.GlassSelector);
        bool unfolding = !SettingsMotion.Enabled(app) || glassPopup.IsOpen && glassDrop.Clip is not null; await Task.Delay(700);
        Check("Glas-Menü fährt weich auf und zeigt danach alle Einträge", unfolding && glassDrop.IsVisible && glassDrop.ActualHeight > 3 * 30 && glassDrop.Clip is null, $"Höhe={glassDrop.ActualHeight:0}");
        var glassField = (System.Windows.Controls.Border)settings.GlassSelector.Template.FindName("Field", settings.GlassSelector);
        bool squareOpen = glassField.CornerRadius.BottomLeft == 0;
        settings.GlassSelector.IsDropDownOpen = false; await Task.Delay(90); bool folding = !SettingsMotion.Enabled(app) || glassPopup.IsOpen; bool squareWhileFolding = !SettingsMotion.Enabled(app) || glassField.CornerRadius.BottomLeft == 0; await Task.Delay(600);
        Check("Glas-Menü fährt weich wieder ein und schließt danach", folding && !glassPopup.IsOpen);
        Check("Glas-Feld bleibt unten eckig, bis das Menü ganz eingefahren ist, und rundet dann", squareOpen && squareWhileFolding && glassField.CornerRadius.BottomLeft > 0, $"offen={squareOpen}, beim Einfahren={squareWhileFolding}, danach={glassField.CornerRadius.BottomLeft}");
        settings.GlassSelector!.SelectedIndex = 1; settings.RoundingSlider!.Value = 18;
        Check("Gemeinsame Rundung skaliert Miniatur und Ordner proportional", Math.Abs(app.State.Settings.BubbleCornerRadius - 76 * .18) < .001 && app.State.Settings.CornerRoundness == 18);
        // The picture used for the hand-over must sit exactly on the page it shows: compared pixel by
        // pixel with the window itself, wherever the picture is opaque (text, sliders, buttons).
        double bodyMismatch = SnapshotMismatch(settings, settings.PageBody!, out int bodyPixels), paneMismatch = SnapshotMismatch(settings, settings.PagePane, out int panePixels);
        Check("Bild der alten Seite liegt pixelgenau auf der Seite (kein Versatz, keine Streckung)", bodyMismatch < 4 && paneMismatch < 4 && bodyPixels > 300 && panePixels > 300, $"Seite={bodyMismatch:0.0} ({bodyPixels} px), Fläche={paneMismatch:0.0} ({panePixels} px)");
        SaveImage(settings, Path.Combine(app.DataDirectory, "handover-before.png"));
        settings.SelectScope(AppearanceScope.Window); await Task.Delay(60); double midOpacity = settings.PageBody!.Opacity;
        SaveImage(settings, Path.Combine(app.DataDirectory, "handover-mid.png"));
        var oldPage = System.Windows.Documents.AdornerLayer.GetAdornerLayer(settings.PagePane)?.GetAdorners(settings.PagePane)?.FirstOrDefault();
        Check("Miniatur zu Ordner zeigt zuerst das Bild der alten Seite, das dann ausblendet", !SettingsMotion.Enabled(app) || oldPage is { Opacity: > .2 } && oldPage.RenderSize.Width > 100 && oldPage.RenderSize.Height > 100, $"Bild={oldPage?.Opacity:0.00}, Größe={oldPage?.RenderSize}");
        await Task.Delay(700);
        Check("Miniatur zu Ordner blendet erst aus und dann die neue Seite ein", !SettingsMotion.Enabled(app) || midOpacity < .05 && settings.PageBody!.Opacity == 1, $"mitten={midOpacity:0.00}, danach={settings.PageBody!.Opacity:0.00}");
        settings.TransparencySlider!.Value = 37;
        Check("Ordnertransparenz gilt gemeinsam und unabhängig von App und Miniatur", Math.Abs(app.State.Settings.WindowOpacity - .63) < .001 && app.State.Groups.All(g => g.WindowOpacity is null) && app.State.Settings.Opacity == .35 && app.State.Settings.AppOpacity == originalAppOpacity && settings.GlassSelector is null && settings.RoundingSlider is null);
        double smaller = settings.AppearancePreview.Width; settings.SizeSlider!.Value = 432;
        Check("Größenregler verändert die Vorschau direkt im Maßstab 1 zu 3", settings.AppearancePreview.Width > smaller && Math.Abs(settings.AppearancePreview.Width * 3 - 432) < .001 && settings.PreviewFootprint.Width == 432);
        var expectedFootprint = settings.PreviewFootprint; var boundsBeforeLarge = Native.Bounds(settings);
        settings.PreviewScaleButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(60);
        settings.PreviewScaleButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(1300); // Double click: the second one is dropped.
        var largeScroll = Descendants(settings).OfType<System.Windows.Controls.ScrollViewer>().Single(s => ReferenceEquals(s.Content, settings.AppearancePreview.Parent)); var boundsLarge = Native.Bounds(settings);
        var largeWork = Native.WorkArea(boundsLarge.X + boundsLarge.Width / 2, boundsLarge.Y + boundsLarge.Height / 2);
        Check("1:1 erweitert das Fenster nach rechts und unten, bis der Ordner ganz zu sehen ist", (largeScroll.ScrollableWidth <= 1 || boundsLarge.Width >= largeWork.Width - 1) && (largeScroll.ScrollableHeight <= 1 || boundsLarge.Height >= largeWork.Height - 1) && boundsLarge.X == boundsBeforeLarge.X, $"vorher={boundsBeforeLarge}, 1:1={boundsLarge}, Rest={largeScroll.ScrollableWidth:0}x{largeScroll.ScrollableHeight:0}");
        Check("Originalvorschau hat echte Ordnermaße ohne Verkleinerung", Math.Abs(settings.AppearancePreview.Width - expectedFootprint.Width) < .001 && Math.Abs(settings.AppearancePreview.Height - expectedFootprint.Height) < .001);
        SaveImage(settings, Path.Combine(app.DataDirectory, "window-preview-actual-size.png"));
        var previewScroll = Descendants(settings).OfType<System.Windows.Controls.ScrollViewer>().Single(s => ReferenceEquals(s.Content, settings.AppearancePreview.Parent));
        previewScroll.ScrollToRightEnd(); previewScroll.ScrollToBottom(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Originalvorschau lässt sich bis zu den verdeckten Rändern scrollen", (previewScroll.ScrollableWidth <= 0 || previewScroll.HorizontalOffset > 0) && (previewScroll.ScrollableHeight <= 0 || previewScroll.VerticalOffset > 0) && settings.PreviewFootprint == expectedFootprint, $"scrollbar {previewScroll.ScrollableWidth:0}x{previewScroll.ScrollableHeight:0}");
        previewScroll.ScrollToLeftEnd(); previewScroll.ScrollToTop();
        settings.PreviewScaleButton.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(1300);
        Check("Vorschau lässt sich ohne Änderung der echten Ordnergröße zurück auf 1 zu 3 schalten", Math.Abs(settings.AppearancePreview.Width * 3 - expectedFootprint.Width) < .001 && settings.PreviewFootprint == expectedFootprint);
        var boundsBackSmall = Native.Bounds(settings);
        Check("Zurück auf 1:3 gleitet das Fenster genau an Platz und Größe von vorher", Math.Abs(boundsBackSmall.X - boundsBeforeLarge.X) <= 1 && Math.Abs(boundsBackSmall.Y - boundsBeforeLarge.Y) <= 1 && Math.Abs(boundsBackSmall.Width - boundsBeforeLarge.Width) <= 1 && Math.Abs(boundsBackSmall.Height - boundsBeforeLarge.Height) <= 1, $"vorher={boundsBeforeLarge}, zurück={boundsBackSmall}");
        settings.PreviewScaleButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent)); await Task.Delay(1300);
        settings.SelectScope(AppearanceScope.Bubbles); await Task.Delay(800); var boundsLeft = Native.Bounds(settings);
        Check("Von 1:1 direkt zur Miniatur gleitet das Fenster ebenfalls zurück", Math.Abs(boundsLeft.Width - boundsBeforeLarge.Width) <= 1 && Math.Abs(boundsLeft.Height - boundsBeforeLarge.Height) <= 1, $"vorher={boundsBeforeLarge}, danach={boundsLeft}");
        settings.SelectScope(AppearanceScope.Window); await Task.Delay(800);
        Check("Passt 1:3 schon, bleibt das Fenster beim Wechsel in den Ordner-Tab gleich", Native.Bounds(settings).Height == boundsLeft.Height, $"vorher={boundsLeft.Height}, jetzt={Native.Bounds(settings).Height}");
        settings.SelectScope(AppearanceScope.Bubbles); settings.Height = 510; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        settings.SelectScope(AppearanceScope.Window); await Task.Delay(800);
        var tabScroll = Descendants(settings).OfType<System.Windows.Controls.ScrollViewer>().Single(s => ReferenceEquals(s.Content, settings.AppearancePreview.Parent));
        Check("Passt 1:3 nicht, wächst das Fenster im Ordner-Tab genau so weit nach unten", tabScroll.ScrollableHeight <= 1 && Math.Abs(settings.AppearancePreview.Width * 3 - expectedFootprint.Width) < .001, $"Rest={tabScroll.ScrollableHeight:0.#}, Höhe={settings.ActualHeight:0}");
        settings.Height = 760; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        SaveImage(settings, Path.Combine(app.DataDirectory, "window-settings.png"));
        settings.Close(); app.Open(app.Bubbles[0]); await Task.Delay(200); await SettleMotion();
        Check("Live-Vorschau entspricht der echten Rasterhöhe und -breite", Math.Abs(app.CurrentFlyout!.ActualWidth - expectedFootprint.Width) < 2 && Math.Abs(app.CurrentFlyout.ActualHeight - expectedFootprint.Height) < 2);
        Check("Window-Größe skaliert das echte Raster und seine Icons", Math.Abs(app.CurrentFlyout!.Width - 432) < 1 && Descendants(app.CurrentFlyout).OfType<System.Windows.Controls.Image>().Any(i => i.Width > 72));
        byte firstOpacity = PixelAlpha(app.CurrentFlyout!, 216, app.CurrentFlyout!.ActualHeight - 8);
        app.Open(app.Bubbles[1]); await Task.Delay(200); await SettleMotion();
        Check("Größe und Transparenz gelten auch für den anderen Ordner", Math.Abs(app.CurrentFlyout!.Width - 432) < 1 && PixelAlpha(app.CurrentFlyout!, 216, app.CurrentFlyout!.ActualHeight - 8) == firstOpacity);
        app.Open(app.Bubbles[0]); await Task.Delay(200); await SettleMotion();
        Check("Window rundet auch die äußere Windows-Fläche", HasRoundedRegion(app.CurrentFlyout!));
        Check("Ordner verwendet eine transparente Alpha-Fläche ohne DWM-Hintergrundrechteck", app.CurrentFlyout!.AllowsTransparency && ((long)Native.GetWindowLongPtr(Native.Handle(app.CurrentFlyout), Native.GwlExStyle) & 0x80000) != 0 && Native.DwmGetWindowAttribute(Native.Handle(app.CurrentFlyout), 38, out int backdrop, 4) == 0 && backdrop == 1);
        Check("Ordner-Außenecke ist tatsächlich transparent gerendert", PixelAlpha(app.CurrentFlyout!, 1, 1) == 0);
        app.State.Settings.Glass = .45; app.ApplyAppearance(); byte clearAlpha = PixelAlpha(app.CurrentFlyout!, 216, app.CurrentFlyout!.ActualHeight - 8);
        app.State.Settings.Glass = .85; app.ApplyAppearance(); byte matteAlpha = PixelAlpha(app.CurrentFlyout!, 216, app.CurrentFlyout!.ActualHeight - 8);
        Check("Klar und Matt unterscheiden sich sichtbar im gerenderten Material", matteAlpha - clearAlpha > 30, $"Klar-Alpha={clearAlpha}, Matt-Alpha={matteAlpha}");
        // Frost and normal folders must share the same alpha surface; a native
        // region alone does not clip a separate DWM system backdrop on all builds.
        app.ShowSettings(); settings = System.Windows.Application.Current.Windows.OfType<SettingsWindow>().Single();
        settings.SelectScope(AppearanceScope.Window); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        double normalFolderOpacity = app.State.Settings.WindowOpacity, miniatureOpacity = app.State.Settings.Opacity;
        var frostButton = settings.FrostedFoldersButton!;
        var actionOrigin = frostButton.TranslatePoint(new Point(), settings);
        var scaleOrigin = settings.PreviewScaleButton!.TranslatePoint(new Point(), settings);
        Check("Milchglas sitzt links neben dem Maßstab mit gleicher Höhe und neutralem Hintergrund", !app.State.Settings.FrostedFolders && actionOrigin.X < scaleOrigin.X && Math.Abs(actionOrigin.Y - scaleOrigin.Y) < 1 && Equals(frostButton.Background, settings.PreviewScaleButton.Background));
        frostButton.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Milchglas blendet die gesamte Transparenzzeile aus und zeigt den aktiven grünen Knopf", settings.TransparencySlider is null && !Descendants(settings).OfType<System.Windows.Controls.TextBlock>().Any(t => t.Text.Contains("Transparenz")) && ((SolidColorBrush)settings.FrostedFoldersButton!.Background).Color == Ui.Brush("#087F4B").Color && app.State.Settings.WindowOpacity == normalFolderOpacity && app.State.Settings.Opacity == miniatureOpacity);
        app.Flush();
        Check("Milchglas-Auswahl wird ohne Änderung der normalen Transparenz gespeichert", StateStore.Read(app.Store.Path).Settings.FrostedFolders && StateStore.Read(app.Store.Path).Settings.WindowOpacity == normalFolderOpacity);
        settings.FrostedFoldersButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Ausschalten stellt die ursprüngliche Ordnertransparenz im Regler wieder her", Math.Abs(settings.TransparencySlider!.Value - (1 - normalFolderOpacity) * 100) < .001);
        settings.FrostedFoldersButton!.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Erneutes Einschalten entfernt den Regler bei weiterhin nutzbarer Größensteuerung", settings.TransparencySlider is null && settings.SizeSlider!.IsVisible && settings.FrostedFoldersButton!.IsVisible);
        SaveImage(settings, Path.Combine(app.DataDirectory, "frosted-folder-settings.png"));
        var frostStops = ((LinearGradientBrush)Ui.WindowGlass(app.State.Settings, app.State.Groups[0])).GradientStops.Select(s => s.Color).ToArray();
        double sharedGlass = app.State.Settings.Glass; string? groupColor = app.State.Groups[0].Color;
        app.State.Settings.Glass = .45; app.State.Groups[0].Color = "#FF0000"; app.ApplyAppearance();
        Check("Milchglas übernimmt weder Miniaturfarbe noch gemeinsamen Klar-Matt-Stil", ((LinearGradientBrush)Ui.WindowGlass(app.State.Settings, app.State.Groups[0])).GradientStops.Select(s => s.Color).SequenceEqual(frostStops));
        app.State.Settings.Glass = sharedGlass; app.State.Groups[0].Color = groupColor; app.ApplyAppearance();
        settings.Left += 40; settings.Top += 24; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); double closedLeft = settings.Left, closedTop = settings.Top;
        bool desktopRendered = DesktopBackdrop.RefreshNow();
        Check("Explorer liefert den Desktop ohne eigene Fenster für die Glasprobe", desktopRendered);
        settings.Close(); await Task.Delay(300);
        double? backdropError = await BackdropMismatch(app.Bubbles[0]);
        Check("Desktop-Füllung deckt sich pixelgenau mit dem Bildschirm", backdropError is not { } mismatch || mismatch < 4,
            backdropError is { } shown ? $"mittlere Abweichung {shown:0.00}" : "übersprungen: Miniatur nicht frei sichtbar oder keine Probe");
        int exclusionsBefore = BubbleWindow.CaptureExclusions;
        app.Open(app.Bubbles[0]); await Task.Delay(250); await SettleMotion();
        var frosted = app.CurrentFlyout!;
        Check("Ordner öffnen sperrt die Miniatur nie für Bildschirmaufnahmen (kein Aufblinken in OBS)", !desktopRendered || BubbleWindow.CaptureExclusions == exclusionsBefore);
        Check("Milchglas verwendet eine einzige Alpha-Fläche ohne rechteckigen DWM-Glaslayer", frosted.Frosted && frosted.AllowsTransparency && ((long)Native.GetWindowLongPtr(Native.Handle(frosted), Native.GwlExStyle) & 0x80000) != 0 && Native.DwmGetWindowAttribute(Native.Handle(frosted), 38, out int frostBackdrop, 4) == 0 && frostBackdrop == 1);
        bool samplingEnabled = !SystemParameters.HighContrast && Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", 1) is not 0;
        Check("Milchglas übernimmt den tatsächlichen Hintergrund bei erlaubter Windows-Transparenz", !samplingEnabled || frosted.HasFrostSample);
        var frostPattern = FrostPattern();
        var blurred = FolderFrost.Blur(frostPattern, new Int32Rect(24, 24, 112, 112));
        Check("Milchglas weichzeichnet den Hintergrund ohne ihn durch eine einfarbige Fläche zu ersetzen", Math.Abs(BitmapPixel(blurred, 55, 56).R - BitmapPixel(blurred, 56, 56).R) < 40 && BitmapPixel(blurred, 104, 56).R - BitmapPixel(blurred, 8, 56).R > 180);
        frosted.SetFrostSampleForTest(blurred); // Images contain only fixture pixels, never a user desktop capture.
        Check("Milchglas beschneidet alle vier nativen Ecken und die tatsächlichen Glaspixel", AllCornersClipped(frosted) && AllCornerPixelsTransparent(frosted));
        SaveImage(frosted, Path.Combine(app.DataDirectory, "frosted-folder-surface.png"));
        double savedRoundness = app.State.Settings.CornerRoundness;
        app.State.Settings.CornerRoundness = 45; app.ApplyAppearance(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Milchglas übernimmt starke Rundung einschließlich unsichtbarer Hintergrundpixel", AllCornersClipped(frosted) && !RegionContains(frosted, 12, 12) && PixelAlpha(frosted, 12, 12) == 0 && AllCornerPixelsTransparent(frosted));
        Native.SetWindowRgn(Native.Handle(frosted), 0, true); // Simulate a later native/WPF reset without a size change.
        Ui.RefreshRounding(frosted);
        Check("Verlorene native Kontur wird bei unveränderten Maßen wiederhergestellt", AllCornersClipped(frosted));
        app.State.Settings.CornerRoundness = 0; app.ApplyAppearance(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Null Rundung ist auch bei Milchglas wirklich rechteckig", RegionContains(frosted, 1, 1));
        app.State.Settings.CornerRoundness = savedRoundness; app.ApplyAppearance(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        frosted.Width += 24; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Milchglaskontur bleibt auch nach nativer Größenänderung vollständig transparent gerundet", AllCornersClipped(frosted) && AllCornerPixelsTransparent(frosted));
        Check("Milchglas erfasst den Hintergrund einmal pro Öffnen und nicht bei Regleränderungen", frosted.FrostCaptureCount == 1);
        app.State.Settings.FrostedFolderOpacity = 0; app.ApplyAppearance(); await Task.Delay(200); await SettleMotion();
        Check("Alter vollständig transparenter Milchglaswert kann den neuen Effekt nicht unsichtbar machen", app.CurrentFlyout!.Frosted && FolderAppearance.Opacity(app.State.Settings) == .55);
        app.CloseFlyout(); GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect();
        await SettleWindows();
        using var frostProcess = Process.GetCurrentProcess(); frostProcess.Refresh(); int frostHandles = frostProcess.HandleCount;
        int frostWindows = OnScreen();
        for (int i = 0; i < 12; i++) { app.Open(app.Bubbles[0]); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); app.CloseFlyout(); }
        // Folding folders finish their close animation first; count only after every window has gone.
        await SettleWindows();
        Check("Zurückfaltende Ordner und ihre Übergangsfenster schließen vollständig", OnScreen() == frostWindows);
        GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); frostProcess.Refresh();
        Check("Wiederholtes Öffnen und Schließen von Milchglas bindet keine stetig wachsenden Handles", frostProcess.HandleCount - frostHandles < 25);
        app.Open(app.Bubbles[0]); await Task.Delay(150); await SettleMotion();
        app.State.Settings.FrostedFolders = false; app.ApplyAppearance(); await Task.Delay(200); await SettleMotion();
        Check("Milchglas aus stellt den bisherigen transparenten Ordnermodus vollständig wieder her", app.CurrentFlyout is { AllowsTransparency: true, Frosted: false } && app.State.Settings.WindowOpacity == normalFolderOpacity && app.State.Settings.Opacity == miniatureOpacity && PixelAlpha(app.CurrentFlyout, 216, app.CurrentFlyout.ActualHeight - 8) == matteAlpha);
        app.State.Settings.WindowOpacity = 0; app.ApplyAppearance();
        Check("100 Prozent Transparenz entfernt Ordnerfläche und Rahmen bei sichtbaren Icons", PixelAlpha(app.CurrentFlyout!, 216, app.CurrentFlyout!.ActualHeight - 8) == 0 && PixelAlpha(app.CurrentFlyout!, 216, app.CurrentFlyout!.ActualHeight - 1) == 0 && Descendants(app.CurrentFlyout!).OfType<System.Windows.Controls.Image>().All(i => i.Opacity == 1 && i.Source is not null));
        app.State.Settings.Glass = .55; app.State.Settings.WindowOpacity = .63; app.ApplyAppearance();
        app.CloseFlyout(); app.ShowSettings(); settings = System.Windows.Application.Current.Windows.OfType<SettingsWindow>().Single();
        Check("Verwaltung öffnet sich dort, wo sie geschlossen wurde", Math.Abs(settings.Left - closedLeft) < 1.5 && Math.Abs(settings.Top - closedTop) < 1.5, $"geschlossen={closedLeft:0},{closedTop:0}, geöffnet={settings.Left:0},{settings.Top:0}");
        settings.SelectScope(AppearanceScope.Bubbles); settings.TransparencySlider!.Value = 82;
        Check("Miniatur bietet gemeinsamen Rundungsregler", settings.RoundingSlider is not null && app.State.Settings.CornerRoundness == 18);
        Check("Miniaturtransparenz gilt für alle und lässt den Ordnerwert unverändert", Math.Abs(app.State.Settings.Opacity - .18) < .001 && app.State.Groups.All(g => g.Opacity is null) && Math.Abs(app.State.Settings.WindowOpacity - .63) < .001);
        settings.TransparencySlider!.Value = 100;
        Check("Miniaturtransparenz bis 100 Prozent ohne Änderung am Ordner", app.State.Settings.Opacity == 0 && Math.Abs(app.State.Settings.WindowOpacity - .63) < .001);
        Check("Miniatur-Fläche wird bei 100 Prozent tatsächlich transparent", PixelAlpha(app.Bubbles[0], 52, 6) == 0);
        settings.SizeSlider!.Value = 120; await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Miniatur-Größenregler skaliert alle Desktop-Bubbles und ihre Rundung", app.Bubbles.All(b => Math.Abs(b.Width - 148) < 1) && Math.Abs(app.State.Settings.BubbleCornerRadius - 120 * .18) < .001);
        app.State.Groups[0].Opacity = null; app.State.Groups[0].WindowOpacity = null; app.State.Groups[0].Color = null; app.State.Groups[0].WindowColor = null;
        app.State.Settings.Opacity = .35; app.State.Settings.WindowOpacity = .35; app.State.Settings.MiniatureSize = 76;
        app.State.Settings.TileSize = 116; app.State.Settings.CornerRoundness = 14; app.ApplyAppearance(); settings.RefreshPage();
        SaveImage(app.Bubbles[0], Path.Combine(app.DataDirectory, "bubble-light.png"));
        settings.Close(); await Task.Delay(300);
        Check("Verwaltung geschlossen, Desktop-Bubbles bleiben sichtbar", app.Bubbles.All(b => Native.IsWindowVisible(Native.Handle(b))));
        if (desktopPoint is not null)
        {
            var bounds = Native.Bounds(app.Bubbles[0]);
            var hit = Native.WindowFromPoint(new Native.Point { X = (int)(bounds.X + bounds.Width / 2), Y = (int)(bounds.Y + 38) });
            Check("Desktop-Bubble nach Schließen der Verwaltung anklickbar", hit == Native.Handle(app.Bubbles[0]));
        }
        // A folder that just finished folding ignores a click on its miniature for 240 ms (the click
        // that closed it); start from a quiet desktop.
        await SettleWindows(); await Task.Delay(300);
        app.Toggle(app.Bubbles[0]); await Task.Delay(120);
        // A second click on the miniature while the folder still opens must not fold it back.
        var openingFolder = app.CurrentFlyout; bool clickedWhileOpening = openingFolder?.Opening == true;
        if (clickedWhileOpening) app.Toggle(app.Bubbles[0]);
        await Task.Delay(600);
        Native.GetWindowThreadProcessId(Native.GetForegroundWindow(), out uint foregroundProcess);
        string foregroundName; try { foregroundName = Process.GetProcessById((int)foregroundProcess).ProcessName; } catch (ArgumentException) { foregroundName = "?"; }
        Check("Flyout öffnet", app.CurrentFlyout is { IsVisible: true }, $"Ordner={openingFolder is not null}, geklickt={clickedWhileOpening}, aktuell={app.CurrentFlyout is not null}, sichtbar={openingFolder?.IsVisible}, aktiv={openingFolder?.IsActive}, Vordergrund={foregroundName}");
        Check("Klick während des Öffnens lässt die Animation ungestört zu Ende laufen", !clickedWhileOpening || ReferenceEquals(app.CurrentFlyout, openingFolder) && openingFolder is { IsVisible: true });
        await SettleMotion();
        // Lost focus meanwhile (another window came to the front): it folded away after landing, as
        // intended. Open it once more for the checks below.
        if (app.CurrentFlyout is null) { await SettleWindows(); await Task.Delay(300); app.Open(app.Bubbles[0]); await Task.Delay(200); await SettleMotion(); }
        Check("Geöffnetes Raster enthält keinerlei sichtbaren Text", !Descendants(app.CurrentFlyout!).OfType<System.Windows.Controls.TextBlock>().Any());
        Check("Kacheln behalten zugängliche App-Namen", Descendants(app.CurrentFlyout!).OfType<System.Windows.Controls.Button>().All(b => !string.IsNullOrWhiteSpace(System.Windows.Automation.AutomationProperties.GetName(b))));
        Check("Mini-Bubble während geöffnetem Raster ausgeblendet", app.Bubbles[0].Expanded && !app.Bubbles[0].TileVisible);
        var anchorBounds = Native.Bounds(app.Bubbles[0]); var popupBounds = Native.Bounds(app.CurrentFlyout!);
        var workArea = Native.WorkArea(anchorBounds.X + anchorBounds.Width / 2, anchorBounds.Y + anchorBounds.Height / 2);
        var expectedPopup = Placement.Flyout(anchorBounds, popupBounds.Width, popupBounds.Height, workArea);
        Check("Raster mittig über Bubble und im Arbeitsbereich", Math.Abs(popupBounds.X - expectedPopup.X) < 2 && Math.Abs(popupBounds.Y - expectedPopup.Y) < 2, $"Anchor={anchorBounds}; Popup={popupBounds}; erwartet={expectedPopup}; Work={workArea}");
        SaveImage(app.CurrentFlyout!, Path.Combine(app.DataDirectory, "flyout-light.png"));
        Check("Flyout ohne Taskbar", ((long)Native.GetWindowLongPtr(Native.Handle(app.CurrentFlyout!), Native.GwlExStyle) & Native.WsExToolWindow) != 0);
        var sorting = app.CurrentFlyout!;
        var originalOrder = sorting.Group.Items.ToArray();
        var iconButtons = Descendants(sorting).OfType<System.Windows.Controls.Button>().ToArray();
        iconButtons[0].RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.PreviewMouseLeftButtonDownEvent });
        Check("Gedrückthalten startet zunächst nur den 500-ms-Timer", sorting.Reorder.HoldPending && !sorting.Reorder.IsSorting);
        iconButtons[0].RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.PreviewMouseLeftButtonUpEvent });
        await Task.Delay(600);
        Check("Kurzer Klick aktiviert keinen Sortiermodus und bleibt startfähig", !sorting.Reorder.IsSorting && !sorting.Reorder.HoldPending && !sorting.Reorder.ConsumeClick());
        iconButtons[0].RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.PreviewMouseLeftButtonDownEvent });
        await Task.Delay(650);
        Check("Langes Halten aktiviert Sortieren und unterdrückt App-Start", sorting.Reorder.IsSorting && !sorting.Reorder.HoldPending && sorting.Reorder.ConsumeClick());
        Check("Sortiermodus animiert nur Symbole und beachtet Windows-Bewegungseinstellungen", !app.State.Settings.Animations || !SystemParameters.ClientAreaAnimation || iconButtons.Skip(1).Select(b => (System.Windows.Controls.Image)b.Content).Any(i => i.RenderTransform is RotateTransform { HasAnimatedProperties: true }));
        sorting.Reorder.CancelPress();
        iconButtons[0].RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.PreviewMouseLeftButtonDownEvent });
        Check("Im Sortiermodus greift der nächste Druck sofort ein Symbol", sorting.Reorder.HasPickedEntry);
        sorting.Reorder.ReleaseAt(iconButtons[^1].TranslatePoint(new Point(iconButtons[^1].ActualWidth / 2, iconButtons[^1].ActualHeight / 2), sorting)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        var expectedOrder = originalOrder.ToArray(); (expectedOrder[0], expectedOrder[^1]) = (expectedOrder[^1], expectedOrder[0]);
        Check("Ablegen tauscht nur die beiden Plätze und aktualisiert die gespeicherte Reihenfolge", sorting.Group.Items.SequenceEqual(expectedOrder) && StateStore.Read(app.Store.Path).Groups[0].Items.Select(e => e.Id).SequenceEqual(expectedOrder.Select(e => e.Id)), "Ist: " + string.Join(", ", sorting.Group.Items.Select(e => e.Name)) + "; erwartet: " + string.Join(", ", expectedOrder.Select(e => e.Name)));
        Check("Nach Platztausch bleibt Sortieren aktiv und die Anzahl gleich", sorting.Reorder.IsSorting && Descendants(sorting).OfType<System.Windows.Controls.Button>().Count() == originalOrder.Length);
        var reorderedButton = Descendants(sorting).OfType<System.Windows.Controls.Button>().First();
        reorderedButton.RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.PreviewMouseLeftButtonDownEvent });
        sorting.Reorder.ReleaseAt(new Point(-5, -5));
        Check("Loslassen außerhalb des Ordners bricht den Griff ohne Platztausch ab", sorting.Reorder.IsSorting && !sorting.Reorder.HasPickedEntry && sorting.Group.Items.SequenceEqual(expectedOrder));
        var sortEscape = new System.Windows.Input.KeyEventArgs(System.Windows.Input.Keyboard.PrimaryDevice, PresentationSource.FromVisual(sorting)!, Environment.TickCount, System.Windows.Input.Key.Escape) { RoutedEvent = System.Windows.Input.Keyboard.PreviewKeyDownEvent };
        sorting.RaiseEvent(sortEscape);
        Check("Esc beendet zuerst das Sortieren und stoppt die Wackelanimationen", sorting.IsVisible && !sorting.Reorder.IsSorting && Descendants(sorting).OfType<System.Windows.Controls.Button>().All(b => ((System.Windows.Controls.Image)b.Content).RenderTransform == Transform.Identity));
        app.Shortcuts.Swap(app.State, sorting.Group, originalOrder[0], originalOrder[^1]); app.Changed();
        app.ShowSettings(); settings = System.Windows.Application.Current.Windows.OfType<SettingsWindow>().Single();
        await SettleWindows();
        if (app.Bubbles[0].GlassBounds() is { } tileGlass)
        {
            // The open/close motion starts and lands every icon on the miniature's own drawing.
            var gridLayout = app.Bubbles[0].GridLayout(tileGlass); int gridIndex = 0, measured = 0; double worst = 0;
            foreach (var image in app.Bubbles[0].GridImages())
            {
                int index = gridIndex++;
                if (image.Source is null || image.ActualWidth <= 0) continue;
                double aspect = image.Source.Width / image.Source.Height;
                var a = image.PointToScreen(new Point()); var b = image.PointToScreen(new Point(image.ActualWidth, image.ActualHeight));
                var drawn = FolderMotion.Fit(new PixelRect(a.X, a.Y, b.X - a.X, b.Y - a.Y), aspect);
                var cell = FolderMotion.MiniatureCell(tileGlass, gridLayout, index, aspect);
                worst = Math.Max(worst, new[] { drawn.X - cell.X, drawn.Y - cell.Y, drawn.Width - cell.Width, drawn.Height - cell.Height }.Max(Math.Abs)); measured++;
            }
            Check("Fliegende Symbole starten und landen exakt auf den Symbolen der Miniatur", measured > 0 && worst < 1, $"Abweichung={worst:0.00} px bei {measured} Symbolen");
        }
        Check("Mini-Bubble nach Schließen wieder sichtbar", !app.Bubbles[0].Expanded && app.Bubbles[0].TileVisible && ((UIElement)app.Bubbles[0].Content).Opacity == 1);
        app.Open(app.Bubbles[0]); await Task.Delay(200); await SettleMotion();
        var glassFolder = app.CurrentFlyout!; var glass = (FrameworkElement)glassFolder.Content;
        glass.RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.PreviewMouseDownEvent });
        glass.RaiseEvent(new System.Windows.Input.MouseButtonEventArgs(System.Windows.Input.Mouse.PrimaryDevice, Environment.TickCount, System.Windows.Input.MouseButton.Left) { RoutedEvent = UIElement.MouseUpEvent });
        await SettleWindows();
        Check("Klick auf eine leere Stelle im Ordner faltet ihn zu", !glassFolder.IsVisible && !app.HasFlyout);
        app.Open(app.Bubbles[0]); await Task.Delay(200); settings.Activate(); await Task.Delay(250); await SettleMotion();
        Check("Fokuswechsel schließt Flyout", !app.HasFlyout);
        app.CloseFlyout(); await SettleWindows();
        app.State.Settings.AutoCloseFolders = true; app.State.Settings.AutoCloseSeconds = 1;
        app.Open(app.Bubbles[0]); await Task.Delay(200); await SettleMotion();
        var autoFolder = app.CurrentFlyout;
        // The real pointer may happen to rest on the folder; then the countdown rightly waits.
        if (autoFolder is { IsMouseOver: false })
        {
            Check("Automatisches Schließen zählt ohne Maus auf dem Ordner", autoFolder.AutoCloseArmed);
            await Task.Delay(1600); await SettleWindows();
            Check("Ordner schließt sich nach der eingestellten Zeit ohne Maus selbst", !app.HasFlyout && !autoFolder.IsVisible);
        }
        app.State.Settings.AutoCloseFolders = false; app.State.Settings.AutoCloseSeconds = 5; app.CloseFlyout(); await SettleWindows();
        app.CloseFlyout(); await Task.Delay(100);
        // Warm up framework template and popup caches before checking repeated lifetime cycles.
        for (int i = 0; i < 5; i++) { app.Open(app.Bubbles[0]); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); app.CloseFlyout(); }
        await SettleWindows();
        GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect();
        using var process = Process.GetCurrentProcess(); process.Refresh(); int before = process.HandleCount; long memoryBefore = GC.GetTotalMemory(true);
        var timings = new List<double>();
        for (int i = 0; i < 60; i++)
        {
            var watch = Stopwatch.StartNew(); app.Open(app.Bubbles[0]);
            await Dispatcher.Yield(DispatcherPriority.ApplicationIdle); watch.Stop(); timings.Add(watch.Elapsed.TotalMilliseconds);
            app.CloseFlyout(); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        }
        await SettleWindows();
        GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); process.Refresh();
        long memoryAfter = GC.GetTotalMemory(true); int after = process.HandleCount;
        Check("60 Öffnen/Schließen-Zyklen", !app.HasFlyout);
        var overlays = System.Windows.Application.Current.Windows.Cast<Window>().Where(w => w.GetType().Name == "GlassOverlay").ToArray();
        Check("Bewegungsfenster werden wiederverwendet und warten unsichtbar", overlays.Length is >= 1 and <= 2 && overlays.All(w => !w.IsVisible) && !FolderMotion.Active, $"bereit={overlays.Length}");
        Check("Keine unbeschränkt steigenden Handles im Kurztest", after - before < 35, $"vorher={before}, nachher={after}");
        Check("Managed-Speicher nach Zyklen", memoryAfter - memoryBefore < 6 * 1024 * 1024, $"Delta={memoryAfter - memoryBefore} Bytes");
        // Resolve a genuine .lnk without rewriting or following it in the configuration.
        var shortcutPath = Path.Combine(app.DataDirectory, "Editor-Test.lnk");
        object shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")!)!;
        object shortcut = ((dynamic)shell).CreateShortcut(shortcutPath);
        try { ((dynamic)shortcut).TargetPath = app.State.Groups[0].Items[0].Target; ((dynamic)shortcut).Save(); }
        finally { Marshal.FinalReleaseComObject(shortcut); Marshal.FinalReleaseComObject(shell); }
        var entry = Targets.Create(shortcutPath);
        Check(".lnk-Ziel aufgelöst", LaunchService.Describe(entry).Contains("notepad.exe", StringComparison.OrdinalIgnoreCase));
        Targets.Add(app.State.Groups[0], entry);
        Check("Originalverknüpfung erhalten", File.Exists(shortcutPath));
        var blankLink = Path.Combine(app.DataDirectory, "\u00A0\u00A0.lnk");
        object nameShell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")!)!;
        object nameShortcut = ((dynamic)nameShell).CreateShortcut(blankLink);
        try { ((dynamic)nameShortcut).TargetPath = app.State.Groups[0].Items[0].Target; ((dynamic)nameShortcut).Save(); }
        finally { Marshal.FinalReleaseComObject(nameShortcut); Marshal.FinalReleaseComObject(nameShell); }
        var blankName = await app.Icons.FriendlyName(blankLink);
        Check("App-Name trotz leerem Verknüpfungsnamen ermittelt", !string.IsNullOrWhiteSpace(blankName) && blankName != "Unbenannt", blankName);
        Check("Unbenannte Originalverknüpfung erhalten", File.Exists(blankLink));
        var marker = Path.Combine(app.DataDirectory, "launch-probe.txt");
        var launchLink = Path.Combine(app.DataDirectory, "Launch-Probe.lnk");
        if (File.Exists(marker)) File.Delete(marker);
        object launchShell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")!)!;
        object launchShortcut = ((dynamic)launchShell).CreateShortcut(launchLink);
        try
        {
            ((dynamic)launchShortcut).TargetPath = Environment.ProcessPath!;
            ((dynamic)launchShortcut).Arguments = $"--launch-probe \"{marker}\"";
            ((dynamic)launchShortcut).Save();
        }
        finally { Marshal.FinalReleaseComObject(launchShortcut); Marshal.FinalReleaseComObject(launchShell); }
        var originalLink = SHA256.HashData(File.ReadAllBytes(launchLink));
        LaunchService.Launch(Targets.Create(launchLink));
        var deadline = Stopwatch.StartNew();
        while (!File.Exists(marker) && deadline.Elapsed.TotalSeconds < 8) await Task.Delay(100);
        Check(".lnk startet Ziel mit Originalargumenten", File.Exists(marker) && File.ReadAllText(marker) == "DesktopBubbles launch probe");
        Check("Start verändert .lnk nicht", originalLink.SequenceEqual(SHA256.HashData(File.ReadAllBytes(launchLink)))) ;
        var dragDesktop = Path.Combine(app.DataDirectory, "drag-fixture-desktop"); Directory.CreateDirectory(dragDesktop);
        var dragGroup = new BubbleGroup(); var dragEntry = Targets.Create(launchLink, "Start-Probe"); dragGroup.Items.Add(dragEntry);
        var outbound = new ShortcutDrag(app, dragGroup, dragEntry, dragDesktop);
        Check("Herausziehen verwendet echte unabhängige .lnk-Kopie", outbound.FilePath != launchLink && File.Exists(outbound.FilePath) && ShortcutVault.Hash(outbound.FilePath) == ShortcutVault.Hash(launchLink));
        Check("Windows-FileDrop enthält ausschließlich die Exportkopie", outbound.Data.GetData(DataFormats.FileDrop) is string[] dropPaths && dropPaths.Length == 1 && dropPaths[0] == outbound.FilePath);
        Check("Natives CF_HDROP rendert die Exportkopie ohne Objekt-Deserialisierung", NativeDropPath(outbound.Data) == outbound.FilePath);
        Check("Interner Drag-Token wird als native Bytes übertragen", NativeToken(outbound.Data) == outbound.Token);
        Check("Drag-Abbruch bestätigt keine Entfernung", !await outbound.Confirmed(DragDropEffects.None));
        File.Copy(outbound.FilePath, outbound.DesktopPath);
        Check("Exportbestätigung prüft tatsächliche Desktop-Datei", await outbound.Confirmed(DragDropEffects.Copy));
        File.WriteAllText(outbound.DesktopPath, "changed"); Check("Veränderte Zieldatei bestätigt keinen Export", !outbound.DesktopConfirmed());
        var programDrag = new ShortcutDrag(app, dragGroup, Targets.Create(Path.Combine(Environment.SystemDirectory, "notepad.exe"), "Editor"), dragDesktop);
        Check("Programm wird als .lnk exportiert, nicht als EXE verschoben", programDrag.FilePath.EndsWith(".lnk") && LaunchService.Describe(Targets.Create(programDrag.FilePath)).Contains("notepad.exe", StringComparison.OrdinalIgnoreCase));
        string returnedProgram = programDrag.WriteToDesktop();
        Check("Desktop-Rückgabe erzeugt eine funktionsfähige Programmverknüpfung", File.Exists(returnedProgram) && LaunchService.Describe(Targets.Create(returnedProgram)).Contains("notepad.exe", StringComparison.OrdinalIgnoreCase));
        Check("Wiederholte Rückgabe verwendet dieselbe geprüfte Kopie", programDrag.WriteToDesktop() == returnedProgram);
        string returnedLink = outbound.WriteToDesktop();
        Check("Desktop-Rückgabe überschreibt keine gleichnamige Datei", returnedLink != outbound.DesktopPath && File.ReadAllText(outbound.DesktopPath) == "changed" && ShortcutVault.Hash(returnedLink) == outbound.Hash);
        var returnGroup = new BubbleGroup(); app.State.Groups.Add(returnGroup);
        var returnEntry = Targets.Create("https://example.com", "Website"); returnGroup.Items.Add(returnEntry);
        string returnedWeb = app.ReturnToDesktop(returnGroup, returnEntry, dragDesktop);
        Check("Aus Gruppe entfernen schreibt URL vor dem Entfernen auf den Desktop", File.ReadAllText(returnedWeb).Contains("URL=https://example.com") && !returnGroup.Items.Contains(returnEntry));
        var failedEntry = Targets.Create(launchLink, "Bleibt erhalten"); returnGroup.Items.Add(failedEntry);
        try { app.ReturnToDesktop(returnGroup, failedEntry, returnedWeb); } catch (IOException) { }
        Check("Fehlgeschlagene Desktop-Rückgabe erhält den Gruppeneintrag", returnGroup.Items.Contains(failedEntry) && File.Exists(launchLink));
        app.State.Groups.Remove(returnGroup); app.Changed();
        outbound.Cleanup(); programDrag.Cleanup();
        var missingEntry = Targets.Create(Path.Combine(app.DataDirectory, "missing-shortcut.lnk"), "Defekter Eintrag");
        var deleteGroup = app.State.Groups[0]; deleteGroup.Items.Add(missingEntry); app.Changed(); app.Open(app.Bubbles[0]); await Task.Delay(250); await SettleMotion();
        var missingButton = Descendants(app.CurrentFlyout!).OfType<System.Windows.Controls.Button>().Single(b => System.Windows.Automation.AutomationProperties.GetName(b) == missingEntry.Name);
        var entryMenu = missingButton.ContextMenu!.Items.OfType<System.Windows.Controls.MenuItem>().ToArray();
        Check("Symbolmenü bietet Starten, Zurück zum Desktop und Aus Gruppe löschen", entryMenu.Select(m => (string)m.Header).SequenceEqual(new[] { "Starten", "Zurück zum Desktop", "Aus Gruppe löschen" }));
        entryMenu[2].RaiseEvent(new RoutedEventArgs(System.Windows.Controls.MenuItem.ClickEvent)); await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        Check("Defekter Eintrag lässt sich über das echte Symbolmenü dauerhaft löschen", !deleteGroup.Items.Contains(missingEntry) && !StateStore.Read(app.Store.Path).Groups.SelectMany(g => g.Items).Any(e => e.Id == missingEntry.Id) && !Descendants(app.CurrentFlyout!).OfType<System.Windows.Controls.Button>().Any(b => System.Windows.Automation.AutomationProperties.GetName(b) == missingEntry.Name));
        app.CloseFlyout();
        // Native vault workflow on a fixture desktop only; never touch the user's desktop files.
        var readOnlyData = Path.Combine(app.DataDirectory, "read-only-storage");
        var readOnlyState = new BubbleState { Groups = [new BubbleGroup { Items = [Targets.Create(Path.Combine(app.DataDirectory, "dead.exe"))] }] };
        string readOnlyPath = Path.Combine(readOnlyData, "groups.json"); new StateStore(readOnlyPath).Save(readOnlyState);
        byte[] beforeMigration = File.ReadAllBytes(readOnlyPath); File.SetAttributes(readOnlyPath, FileAttributes.ReadOnly);
        try
        {
            var redirected = DataLocation.Select(readOnlyData, Path.Combine(app.DataDirectory, "user-storage")); redirected.Prepare();
            Check("Echte schreibgeschützte Konfiguration wird ins Benutzerprofil umgeleitet", redirected.Redirected && DataLocation.IsWritable(redirected.DirectoryPath));
            var relocatedStore = new StateStore(Path.Combine(redirected.DirectoryPath, "groups.json")); var relocatedState = relocatedStore.Load();
            new ShortcutManager(new ShortcutVault(redirected.DirectoryPath, new WindowsShortcutPlatform(Path.Combine(app.DataDirectory, "storage-desktop"))), relocatedStore.Save).RemoveFromGroup(relocatedState, relocatedState.Groups[0], relocatedState.Groups[0].Items[0]);
            Check("Löschen nach Speicherumleitung bleibt nach Neustart gespeichert", relocatedStore.Load().Groups[0].Items.Count == 0 && beforeMigration.SequenceEqual(File.ReadAllBytes(readOnlyPath)));
            Check("Neustart kopiert den entfernten Eintrag nicht aus der geschützten Quelle zurück", DataLocation.Select(readOnlyData, Path.Combine(app.DataDirectory, "user-storage")).DirectoryPath == redirected.DirectoryPath);
        }
        finally { File.SetAttributes(readOnlyPath, FileAttributes.Normal); }
        var fixtureDesktop = Path.Combine(app.DataDirectory, "fixture-desktop"); Directory.CreateDirectory(fixtureDesktop);
        var fixtureData = Path.Combine(app.DataDirectory, "fixture-vault");
        var platform = new WindowsShortcutPlatform(fixtureDesktop);
        var vault = new ShortcutVault(fixtureData, platform);
        var fixtureStore = new StateStore(Path.Combine(fixtureData, "groups.json"));
        var manager = new ShortcutManager(vault, fixtureStore.Save);
        var fixtureState = new BubbleState { Groups = [new BubbleGroup { Name = "Vault-Test" }] };
        var managedSource = Path.Combine(fixtureDesktop, "Launcher.lnk"); File.Copy(launchLink, managedSource);
        Check("Native Copy-Prüfung erhält Ziel, Argumente und Arbeitsverzeichnis", platform.ValidateRelocatedShortcut(launchLink, managedSource));
        string? takeOverWarning = manager.Add(fixtureState, fixtureState.Groups[0], managedSource);
        var managedEntry = fixtureState.Groups[0].Items.Single();
        Check("Native Übernahme entfernt genau das gesicherte Desktop-Original", takeOverWarning is null && !File.Exists(managedSource) && File.Exists(manager.Resolve(managedEntry.Target)), takeOverWarning);
        Check("Gespeicherte .lnk behält alle Bytes", originalLink.SequenceEqual(SHA256.HashData(File.ReadAllBytes(manager.Resolve(managedEntry.Target)))));
        File.Delete(marker);
        LaunchService.Launch(new AppEntry { Target = manager.Resolve(managedEntry.Target) });
        deadline.Restart(); while (!File.Exists(marker) && deadline.Elapsed.TotalSeconds < 8) await Task.Delay(100);
        Check("Übernommene .lnk startet nach Entfernen des Originals", File.Exists(marker));
        manager.Remove(fixtureState, fixtureState.Groups[0], managedEntry);
        Check("Native Wiederherstellung erhält Originalbytes", File.Exists(managedSource) && originalLink.SequenceEqual(SHA256.HashData(File.ReadAllBytes(managedSource)))) ;
        var lockedSource = Path.Combine(fixtureDesktop, "Gesperrt.lnk"); File.Copy(launchLink, lockedSource);
        using (var locked = new FileStream(lockedSource, FileMode.Open, FileAccess.Read, FileShare.Read))
        {
            var warning = manager.Add(fixtureState, fixtureState.Groups[0], lockedSource);
            Check("Gesperrtes Desktop-Original bleibt bei nativer Übernahme erhalten", warning is not null && File.Exists(lockedSource));
        }
        var modifiedSource = Path.Combine(fixtureDesktop, "Changed.lnk"); File.Copy(launchLink, modifiedSource);
        bool changedRejected = false; try { platform.DeleteOriginalIfUnchanged(modifiedSource, new string('0', 64)); } catch (IOException) { changedRejected = true; }
        Check("Native Löschung lehnt geänderten Hash ab", changedRejected && File.Exists(modifiedSource));
        var webSource = Path.Combine(fixtureDesktop, "Web.url"); File.WriteAllText(webSource, "[InternetShortcut]\r\nURL=https://example.com\r\n");
        manager.Add(fixtureState, fixtureState.Groups[0], webSource);
        Check(".url wird geprüft und übernommen, ohne sie zu öffnen", !File.Exists(webSource));
        var externalSource = Path.Combine(fixtureData, "Extern.lnk"); File.Copy(launchLink, externalSource);
        manager.Add(fixtureState, fixtureState.Groups[0], externalSource);
        var externalTarget = fixtureState.Groups[0].Items.Last().Target;
        bool externalStayed = File.Exists(externalSource); File.Delete(externalSource);
        Check("Link außerhalb des persönlichen Desktops wird unabhängig kopiert", externalStayed && File.Exists(manager.Resolve(externalTarget)) && !manager.CanRestore(externalTarget));
        var bundlePath = Path.Combine(fixtureData, "roundtrip.bubbles"); ConfigurationBundle.Export(bundlePath, fixtureState, vault);
        var bundle = ConfigurationBundle.Read(bundlePath);
        var importedVault = new ShortcutVault(Path.Combine(fixtureData, "import"), platform);
        foreach (var payload in bundle.Payloads) importedVault.ImportPayload(payload.Key, payload.Value);
        Check("Bundle enthält nutzbare .lnk/.url ohne Desktop-Eigentum", bundle.Payloads.Count == 3 && bundle.Payloads.Keys.All(t => File.Exists(importedVault.Resolve(t)) && !importedVault.OwnsDesktopOriginal(t)));
        // Name visibility is a presentation preference; the internal name stays stable.
        var hiddenNameGroup = app.State.Groups[1]; hiddenNameGroup.ShowName = false; app.Rebuild(); await Task.Delay(200);
        var hiddenBubble = app.Bubbles.Single(b => b.Group == hiddenNameGroup);
        var viewbox = (System.Windows.Controls.Viewbox)hiddenBubble.Content;
        var canvas = (System.Windows.Controls.Grid)viewbox.Child;
        var stack = (System.Windows.Controls.StackPanel)canvas.Children[0];
        Check("Bubble-Name ausblendbar, interner Name bleibt erhalten", stack.Children.OfType<System.Windows.Controls.TextBlock>().Single().Visibility == Visibility.Collapsed && hiddenNameGroup.Name == "Meine Projekte");
        SaveImage(hiddenBubble, Path.Combine(app.DataDirectory, "bubble-without-name.png"));
        var apps = await app.Icons.StoreApps(); Check("Installierte Apps gelesen", apps.Count > 0, $"{apps.Count} Apps");
        var storeApp = apps.FirstOrDefault(a => Targets.IsStore(a.Target));
        if (storeApp is not null) Check("Store-Icon abgerufen", await app.Icons.Get(storeApp.Target) is not null);
        app.State.Settings.Theme = "Dark"; Ui.ApplyTheme(app.State.Settings); app.Rebuild(); settings.RefreshPage();
        await Task.Delay(350); settings.Show(); settings.Activate(); await Task.Delay(100);
        SaveImage(settings, Path.Combine(app.DataDirectory, "settings-dark.png"));
        app.Open(app.Bubbles[0]); await Task.Delay(350); await SettleMotion();
        SaveImage(app.CurrentFlyout!, Path.Combine(app.DataDirectory, "flyout-dark.png"));
        app.CloseFlyout(); settings.Hide(); app.Changed(); app.Flush();
        Check("Persistenz nach UI-Änderungen", StateStore.Read(app.Store.Path).Groups[0].Items.Count == 5);
        var report = await Diagnostics.Measure(app, 10);
        var result = new
        {
            OS = Environment.OSVersion.VersionString, Date = DateTimeOffset.Now, AppearanceOnly = appearanceOnly, Checks = checks,
            Integration = app.Host.Status, EmbeddedGroups = app.Bubbles.Count(b => b.Embedded),
            OpenMedianMs = timings.Order().ElementAt(timings.Count / 2), OpenMaxMs = timings.Max(),
            HandlesBeforeCycles = before, HandlesAfterCycles = after, ManagedDeltaBytes = memoryAfter - memoryBefore,
            ResourceReport = report,
            NotTested = new[] { "Echter Explorer-Neustart", "Win+D mit Benutzerinteraktion", "Mehrere Monitore und gemischte DPI", "Gaming / GPU / Frametimes", "Beliebige Drittanbieter-Programme / UAC / Store-App-Start", "Drag & Drop mit physischer Maus", "Anmeldung / Autostart" }
                .Concat(appearanceOnly ? new[] { "Desktop-Klickfläche unter fremden Fenstern: im Aussehen-Test ausdrücklich übersprungen" } : Array.Empty<string>()).ToArray()
        };
        File.WriteAllText(Path.Combine(app.DataDirectory, "smoke-results.json"), JsonSerializer.Serialize(result, StateStore.JsonOptions));
    }
    private static Native.Point? FindExposedDesktop()
    {
        var host = Native.FindDesktopHost();
        if (host == 0) return null;
        foreach (var screen in System.Windows.Forms.Screen.AllScreens)
        {
            var area = screen.WorkingArea;
            for (int y = area.Top + 24; y < area.Bottom - 140; y += 160)
            for (int x = area.Left + 24; x < area.Right - 120; x += 220)
            {
                var hit = Native.WindowFromPoint(new Native.Point { X = x + 52, Y = y + 38 });
                if (hit != host && !Native.IsChild(host, hit)) continue;
                var cls = new System.Text.StringBuilder(128); Native.GetClassName(hit, cls, cls.Capacity);
                if (cls.ToString() is "SysListView32" or "SHELLDLL_DefView" or "Progman" or "WorkerW") return new Native.Point { X = x, Y = y };
            }
        }
        return null;
    }
    private static IEnumerable<DependencyObject> Descendants(DependencyObject parent)
    {
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i); yield return child;
            foreach (var nested in Descendants(child)) yield return nested;
        }
    }
    private static bool HasRoundedRegion(Window window) => !RegionContains(window, 0, 0) && RegionContains(window, window.ActualWidth / 2, window.ActualHeight / 2);
    private static bool AllCornersClipped(Window window) => HasRoundedRegion(window)
        && !RegionContains(window, 1, 1) && !RegionContains(window, window.ActualWidth - 2, 1)
        && !RegionContains(window, 1, window.ActualHeight - 2) && !RegionContains(window, window.ActualWidth - 2, window.ActualHeight - 2);
    private static bool AllCornerPixelsTransparent(Window window) => PixelAlpha(window, 1, 1) == 0
        && PixelAlpha(window, window.ActualWidth - 2, 1) == 0 && PixelAlpha(window, 1, window.ActualHeight - 2) == 0
        && PixelAlpha(window, window.ActualWidth - 2, window.ActualHeight - 2) == 0;
    // Waits until no open or close animation is running any more.
    private static async Task SettleMotion()
    {
        for (int i = 0; i < 80; i++)
        {
            var windows = System.Windows.Application.Current.Windows.Cast<Window>();
            if (!windows.Any(w => w is FlyoutWindow { Animating: true } or FlyoutWindow { Prepared: false, IsVisible: true } || IsOverlay(w))) return;
            await Task.Delay(50);
        }
    }
    // Waits until no folder and no motion overlay is open any more (close animations included).
    // The hidden overlay kept ready for the next motion is not a window on screen.
    private static bool IsOverlay(Window w) => w.GetType().Name == "GlassOverlay" && w.IsVisible;
    private static int OnScreen() => System.Windows.Application.Current.Windows.Cast<Window>().Count(w => w.GetType().Name != "GlassOverlay" || w.IsVisible);

    private static async Task SettleWindows()
    {
        for (int i = 0; i < 80; i++)
        {
            var windows = System.Windows.Application.Current.Windows.Cast<Window>();
            if (!windows.Any(w => w is FlyoutWindow || IsOverlay(w))) return;
            await Task.Delay(50);
        }
    }
    private static BitmapSource FrostPattern()
    {
        var pixels = new byte[160 * 160 * 4];
        for (int y = 0; y < 160; y++) for (int x = 0; x < 160; x++)
        {
            int at = (y * 160 + x) * 4; byte value = x < 80 ? (byte)0 : (byte)255;
            pixels[at] = pixels[at + 1] = pixels[at + 2] = value; pixels[at + 3] = 255;
        }
        var result = BitmapSource.Create(160, 160, 96, 96, PixelFormats.Pbgra32, null, pixels, 160 * 4); result.Freeze(); return result;
    }
    // The desktop rendering must line up with the real screen: the tile's spot filled from it
    // matches a capture that hides the tile the old way. Only numbers leave this check, never pixels.
    private static async Task<double?> BackdropMismatch(BubbleWindow bubble)
    {
        var bounds = Native.Bounds(bubble);
        bool exposed = new[] { (.2, .2), (.8, .2), (.5, .5), (.2, .8), (.8, .8) }.All(p =>
            Native.WindowFromPoint(new Native.Point { X = (int)(bounds.X + bounds.Width * p.Item1), Y = (int)(bounds.Y + bounds.Height * p.Item2) }) == Native.Handle(bubble));
        BitmapSource? filled;
        using (FolderFrost.Without(bubble)) filled = FolderFrost.CaptureSharp(bounds, out var _);
        bool excluded = bubble.ExcludeFromCapture(true);
        await Task.Delay(150); Native.DwmFlush();
        var hidden = FolderFrost.CaptureSharp(bounds, out var crop);
        if (excluded) bubble.ExcludeFromCapture(false);
        if (!exposed || filled is null || hidden is null || !excluded) return null;
        int stride = filled.PixelWidth * 4; var a = new byte[stride * filled.PixelHeight]; var b = new byte[a.Length];
        filled.CopyPixels(a, stride, 0); hidden.CopyPixels(b, stride, 0);
        double sum = 0; int count = 0;
        for (int y = crop.Y; y < crop.Y + crop.Height; y++)
            for (int x = crop.X; x < crop.X + crop.Width; x++)
                for (int c = 0; c < 3; c++) { int i = y * stride + x * 4 + c; sum += Math.Abs(a[i] - b[i]); count++; }
        return count == 0 ? 0 : sum / count;
    }
    private static Color BitmapPixel(BitmapSource bitmap, int x, int y)
    {
        var pixel = new byte[4]; bitmap.CopyPixels(new Int32Rect(x, y, 1, 1), pixel, 4, 0);
        return Color.FromArgb(pixel[3], pixel[2], pixel[1], pixel[0]);
    }
    private static byte PixelAlpha(Window window, double x, double y)
    {
        window.UpdateLayout();
        var bitmap = new RenderTargetBitmap((int)Math.Ceiling(window.ActualWidth), (int)Math.Ceiling(window.ActualHeight), 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(window); var pixel = new byte[4]; bitmap.CopyPixels(new Int32Rect((int)x, (int)y, 1, 1), pixel, 4, 0); return pixel[3];
    }
    private static bool RegionContains(Window window, double x, double y)
    {
        nint region = Native.CreateRoundRectRgn(0, 0, 1, 1, 0, 0);
        if (region == 0) throw new InvalidOperationException("Test region allocation failed");
        try
        {
            if (Native.GetWindowRgn(Native.Handle(window), region) == 0) throw new InvalidOperationException("Window has no native clip region");
            double scale = Native.GetDpiForWindow(Native.Handle(window)) / 96d;
            return Native.PtInRegion(region, (int)Math.Round(x * scale), (int)Math.Round(y * scale));
        }
        finally { Native.DeleteObject(region); }
    }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] private static extern uint DragQueryFile(nint drop, uint index, System.Text.StringBuilder? path, uint count);
    [DllImport("ole32.dll")] private static extern void ReleaseStgMedium(ref System.Runtime.InteropServices.ComTypes.STGMEDIUM medium);
    [DllImport("kernel32.dll")] private static extern nint GlobalLock(nint memory);
    [DllImport("kernel32.dll")] private static extern bool GlobalUnlock(nint memory);
    private static string NativeDropPath(DataObject data)
    {
        var format = new System.Runtime.InteropServices.ComTypes.FORMATETC { cfFormat = 15, dwAspect = System.Runtime.InteropServices.ComTypes.DVASPECT.DVASPECT_CONTENT, lindex = -1, tymed = System.Runtime.InteropServices.ComTypes.TYMED.TYMED_HGLOBAL };
        ((System.Runtime.InteropServices.ComTypes.IDataObject)data).GetData(ref format, out var medium);
        try { var path = new System.Text.StringBuilder(32768); DragQueryFile(medium.unionmember, 0, path, (uint)path.Capacity); return path.ToString(); }
        finally { ReleaseStgMedium(ref medium); }
    }
    private static string NativeToken(DataObject data)
    {
        var format = new System.Runtime.InteropServices.ComTypes.FORMATETC { cfFormat = unchecked((short)DataFormats.GetDataFormat(ShortcutDrag.Format).Id), dwAspect = System.Runtime.InteropServices.ComTypes.DVASPECT.DVASPECT_CONTENT, lindex = -1, tymed = System.Runtime.InteropServices.ComTypes.TYMED.TYMED_HGLOBAL };
        ((System.Runtime.InteropServices.ComTypes.IDataObject)data).GetData(ref format, out var medium);
        try { var pointer = GlobalLock(medium.unionmember); try { var bytes = new byte[32]; Marshal.Copy(pointer, bytes, 0, bytes.Length); return System.Text.Encoding.UTF8.GetString(bytes); } finally { GlobalUnlock(medium.unionmember); } }
        finally { ReleaseStgMedium(ref medium); }
    }
    // Mean difference (0..255 per channel) between the hand-over picture of an element and the window
    // as rendered, over the picture's opaque pixels; a shifted or stretched picture scores high.
    private static double SnapshotMismatch(Window window, FrameworkElement element, out int compared)
    {
        window.UpdateLayout(); compared = 0;
        if (SettingsMotion.Snapshot(element) is not { } picture) return 255;
        double scale = VisualTreeHelper.GetDpi(window).DpiScaleX;
        var whole = new RenderTargetBitmap((int)Math.Ceiling(window.ActualWidth * scale), (int)Math.Ceiling(window.ActualHeight * scale), 96 * scale, 96 * scale, PixelFormats.Pbgra32);
        whole.Render(window);
        int w = picture.PixelWidth, h = picture.PixelHeight, ww = whole.PixelWidth, wh = whole.PixelHeight;
        var a = new byte[w * h * 4]; picture.CopyPixels(a, w * 4, 0);
        var b = new byte[ww * wh * 4]; whole.CopyPixels(b, ww * 4, 0);
        var origin = element.TranslatePoint(new Point(), window);
        int ox = (int)Math.Round(origin.X * scale), oy = (int)Math.Round(origin.Y * scale);
        long difference = 0;
        for (int y = 0; y < h; y++) for (int x = 0; x < w; x++)
        {
            int i = (y * w + x) * 4; if (a[i + 3] != 255) continue;
            int bx = ox + x, by = oy + y; if (bx < 0 || by < 0 || bx >= ww || by >= wh) continue;
            int j = (by * ww + bx) * 4;
            difference += Math.Abs(a[i] - b[j]) + Math.Abs(a[i + 1] - b[j + 1]) + Math.Abs(a[i + 2] - b[j + 2]); compared++;
        }
        return compared == 0 ? 255 : difference / (3d * compared);
    }
    private static void SaveImage(Window window, string path)
    {
        window.UpdateLayout();
        var bitmap = new RenderTargetBitmap((int)Math.Ceiling(window.ActualWidth), (int)Math.Ceiling(window.ActualHeight), 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(window); var encoder = new PngBitmapEncoder(); encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using var stream = File.Create(path); encoder.Save(stream);
    }
}
