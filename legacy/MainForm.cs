using System;
using System.Collections.Generic;
using System.Configuration;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.IO.Ports;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using System.Xml.Serialization;
using Ixxat.Vci4;
using Ixxat.Vci4.Bal;
using Ixxat.Vci4.Bal.Can;
using Windows.Devices.Bluetooth;
using Windows.Devices.Bluetooth.GenericAttributeProfile;
using Windows.Devices.Enumeration;
using Windows.Storage.Streams;
using Panel = System.Windows.Forms.Panel;

namespace reblessTerm
{
    public sealed class MainForm : Form
    {
        private readonly ComboBox modeCombo = new ComboBox();
        private readonly ComboBox tcpRoleCombo = new ComboBox();
        private readonly ComboBox portCombo = new ComboBox();
        private readonly ComboBox baudCombo = new ComboBox();
        private readonly ComboBox dataBitsCombo = new ComboBox();
        private readonly ComboBox parityCombo = new ComboBox();
        private readonly ComboBox stopBitsCombo = new ComboBox();
        private readonly TextBox hostText = new TextBox();
        private readonly ComboBox bleDeviceCombo = new ComboBox();
        private readonly ComboBox bleServiceCombo = new ComboBox();
        private readonly ComboBox bleCharacteristicCombo = new ComboBox();
        private readonly Button scanBleButton = new Button();
        private readonly NumericUpDown canChannelNumber = new NumericUpDown();
        private readonly ComboBox canBitrateCombo = new ComboBox();
        private readonly TextBox canIdText = new TextBox();
        private readonly CheckBox canExtendedCheck = new CheckBox();
        private readonly NumericUpDown portNumber = new NumericUpDown();
        private readonly NumericUpDown localPortNumber = new NumericUpDown();
        private readonly Button refreshPortsButton = new Button();
        private readonly Button connectButton = new Button();
        private readonly Button clearButton = new Button();
        private readonly Button sendButton = new Button();
        private readonly TextBox sendText = new TextBox();
        private readonly ComboBox sendFormatCombo = new ComboBox();
        private readonly ComboBox receiveViewCombo = new ComboBox();
        private readonly CheckBox logCheck = new CheckBox();
        private readonly TextBox logPathText = new TextBox();
        private readonly RichTextBox monitorText = new RichTextBox();
        private readonly Label statusLabel = new Label();
        private readonly ActivityIndicator txIndicator = new ActivityIndicator { Label = "TX", ActiveColor = Color.FromArgb(35, 197, 160) };
        private readonly ActivityIndicator rxIndicator = new ActivityIndicator { Label = "RX", ActiveColor = Color.FromArgb(238, 104, 104) };
        private readonly System.Windows.Forms.Timer txActivityTimer = new System.Windows.Forms.Timer { Interval = 250 };
        private readonly System.Windows.Forms.Timer rxActivityTimer = new System.Windows.Forms.Timer { Interval = 250 };
        private readonly System.Windows.Forms.Timer receiveFlushTimer = new System.Windows.Forms.Timer { Interval = 30 };
        private readonly List<byte> pendingReceiveBytes = new List<byte>();
        internal const int ShortcutGroupCount = 10;
        internal const int ShortcutsPerGroup = 10;
        private readonly Button[] shortcutButtons = new Button[ShortcutGroupCount * ShortcutsPerGroup];
        private readonly Button[] shortcutTabButtons = new Button[ShortcutGroupCount];
        private readonly Panel[] shortcutPages = new Panel[ShortcutGroupCount];
        private readonly Panel shortcutPageHost = new Panel();
        private readonly Panel titleBar = new Panel();
        private readonly Label titleLabel = new Label();
        private readonly PictureBox logoPicture = new PictureBox();
        private readonly Button minimizeButton = new Button();
        private readonly Button maximizeButton = new Button();
        private readonly Button closeButton = new Button();
        private readonly Button[] connectionTabButtons = new Button[6];
        private readonly Panel[] connectionPages = new Panel[6];
        private readonly Panel connectionPageHost = new Panel();
        private readonly TableLayoutPanel connectionGrid = new TableLayoutPanel();

        private static readonly Color AppBack = Color.FromArgb(14, 18, 24);
        private static readonly Color PanelBack = Color.FromArgb(24, 30, 38);
        private static readonly Color PanelBorder = Color.FromArgb(47, 57, 70);
        private static readonly Color FieldBack = Color.FromArgb(17, 22, 29);
        private static readonly Color TextMain = Color.FromArgb(236, 242, 248);
        private static readonly Color TextMuted = Color.FromArgb(147, 159, 174);
        private static readonly Color Accent = Color.FromArgb(35, 197, 160);
        private static readonly Color AccentDark = Color.FromArgb(24, 135, 113);
        private static readonly Color ButtonBack = Color.FromArgb(36, 45, 56);
        private static readonly Color ButtonHover = Color.FromArgb(48, 60, 74);

        internal static Color AppBackForDialog => AppBack;
        internal static Color TextMainForDialog => TextMain;
        internal static Color TextMutedForDialog => TextMuted;

        private readonly AppSettings settings;
        private ITransport transport;
        private string currentMode = "Serial";
        private StreamWriter logWriter;
        private int selectedShortcutTab;
        private int selectedConnectionTab;

        public MainForm()
        {
            settings = AppSettings.Load();
            Text = "reblessTerm";
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.CenterScreen;
            MinimumSize = new Size(960, 620);
            Size = new Size(1280, 760);
            Font = new Font("Segoe UI", 9F);
            BackColor = AppBack;
            ForeColor = TextMain;
            DoubleBuffered = true;
            KeyPreview = true;
            receiveFlushTimer.Tick += delegate { FlushReceivedData(); };

            BuildUi();
            LoadSettingsToUi();
            ApplyBranding();
            RefreshSerialPorts();
            UpdateConnectionFields();
            ActiveControl = sendText;
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            SaveSettingsFromUi();
            CloseTransport();
            CloseLog();
            base.OnFormClosing(e);
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            if (keyData == Keys.Enter)
            {
                SendManual();
                return true;
            }

            if (keyData == Keys.Escape)
            {
                ClearMonitor();
                return true;
            }

            return base.ProcessCmdKey(ref msg, keyData);
        }

        private void BuildUi()
        {
            var shell = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 1,
                RowCount = 2,
                BackColor = AppBack,
                Padding = new Padding(1)
            };
            shell.RowStyles.Add(new RowStyle(SizeType.Absolute, 34));
            shell.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            Controls.Add(shell);
            shell.Controls.Add(BuildTitleBar(), 0, 0);

            var root = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 1,
                RowCount = 5,
                Padding = new Padding(8),
                BackColor = AppBack
            };
            root.RowStyles.Add(new RowStyle(SizeType.Absolute, 118));
            root.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            root.RowStyles.Add(new RowStyle(SizeType.Absolute, 82));
            root.RowStyles.Add(new RowStyle(SizeType.Absolute, 154));
            root.RowStyles.Add(new RowStyle(SizeType.Absolute, 24));
            shell.Controls.Add(root, 0, 1);

            root.Controls.Add(BuildConnectionPanel(), 0, 0);
            root.Controls.Add(BuildMonitorPanel(), 0, 1);
            root.Controls.Add(BuildSendPanel(), 0, 2);
            root.Controls.Add(BuildShortcutPanel(), 0, 3);

            statusLabel.Dock = DockStyle.Fill;
            statusLabel.TextAlign = ContentAlignment.MiddleLeft;
            statusLabel.Text = "Ready";
            statusLabel.ForeColor = TextMuted;
            statusLabel.Font = new Font("Segoe UI", 9F, FontStyle.Regular);
            statusLabel.Padding = new Padding(8, 0, 0, 0);
            root.Controls.Add(statusLabel, 0, 4);
        }

        private Control BuildTitleBar()
        {
            titleBar.Dock = DockStyle.Fill;
            titleBar.BackColor = Color.FromArgb(11, 15, 21);
            titleBar.Padding = new Padding(12, 0, 6, 0);
            titleBar.MouseDown += TitleBarMouseDown;

            var layout = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 5,
                RowCount = 1,
                BackColor = titleBar.BackColor
            };
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 42));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 42));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 42));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 2));
            titleBar.Controls.Add(layout);

            titleLabel.Text = "reblessTerm";
            titleLabel.Dock = DockStyle.Fill;
            titleLabel.TextAlign = ContentAlignment.MiddleLeft;
            titleLabel.ForeColor = TextMain;
            titleLabel.Font = new Font("Segoe UI", 9F, FontStyle.Bold);
            titleLabel.MouseDown += TitleBarMouseDown;
            layout.Controls.Add(titleLabel, 0, 0);

            minimizeButton.Text = "-";
            maximizeButton.Text = "□";
            closeButton.Text = "X";
            StyleTitleButton(minimizeButton, false);
            StyleTitleButton(maximizeButton, false);
            StyleTitleButton(closeButton, true);
            minimizeButton.TabStop = false;
            maximizeButton.TabStop = false;
            closeButton.TabStop = false;
            minimizeButton.Click += delegate { WindowState = FormWindowState.Minimized; };
            maximizeButton.Click += delegate { WindowState = WindowState == FormWindowState.Maximized ? FormWindowState.Normal : FormWindowState.Maximized; };
            closeButton.Click += delegate { Close(); };
            layout.Controls.Add(minimizeButton, 1, 0);
            layout.Controls.Add(maximizeButton, 2, 0);
            layout.Controls.Add(closeButton, 3, 0);

            return titleBar;
        }

        private void ApplyBranding()
        {
            if (string.IsNullOrWhiteSpace(settings.CompanyName))
                settings.CompanyName = "reblessTerm";
            if (settings.LogoFileName == null)
                settings.LogoFileName = "logo.png";

            var appTitle = "reblessTerm";
            var title = string.IsNullOrWhiteSpace(settings.CompanyName)
                ? appTitle
                : string.Equals(settings.CompanyName.Trim(), appTitle, StringComparison.OrdinalIgnoreCase)
                    ? appTitle
                    : settings.CompanyName.Trim() + " - " + appTitle;
            Text = title;
            titleLabel.Text = title;
            LoadLogoImage();
        }

        private void LoadLogoImage()
        {
            var oldImage = logoPicture.Image;
            logoPicture.Image = null;
            if (oldImage != null)
                oldImage.Dispose();

            logoPicture.Visible = false;
            var fileName = Path.GetFileName(settings.LogoFileName ?? string.Empty);
            if (string.IsNullOrWhiteSpace(fileName))
                return;

            var path = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, fileName);
            if (!File.Exists(path))
                return;

            try
            {
                using (var stream = File.OpenRead(path))
                using (var image = Image.FromStream(stream))
                    logoPicture.Image = new Bitmap(image);
                logoPicture.Visible = true;
            }
            catch
            {
                logoPicture.Visible = false;
            }
        }

        private Control BuildConnectionPanel()
        {
            var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, RowCount = 2, Padding = new Padding(0, 2, 0, 0), BackColor = PanelBack };
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 190));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 28));
            layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));

            var tabs = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.LeftToRight, WrapContents = false, BackColor = PanelBack };
            var tabNames = new[] { "Serial", "TCP", "UDP", "GATT Client", "GATT Server", "CAN" };
            for (var i = 0; i < tabNames.Length; i++)
            {
                var index = i;
                var button = new Button { Text = tabNames[i], Width = i < 3 ? 86 : i == 5 ? 74 : 112, Height = 24, Margin = new Padding(0, 0, 5, 2) };
                StyleShortcutTabButton(button, i == 0);
                button.Click += delegate { SelectConnectionTab(index); };
                connectionTabButtons[i] = button;
                tabs.Controls.Add(button);
            }
            logoPicture.Dock = DockStyle.Fill;
            logoPicture.Margin = new Padding(12, 0, 0, 6);
            logoPicture.SizeMode = PictureBoxSizeMode.Zoom;
            logoPicture.BackColor = PanelBack;
            logoPicture.Visible = false;

            connectionGrid.Dock = DockStyle.Fill;
            connectionGrid.ColumnCount = 16;
            connectionGrid.RowCount = 2;
            connectionGrid.BackColor = PanelBack;
            for (var i = 0; i < 16; i++)
                connectionGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f / 16f));
            connectionGrid.RowStyles.Add(new RowStyle(SizeType.Absolute, 30));
            connectionGrid.RowStyles.Add(new RowStyle(SizeType.Absolute, 30));

            portCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            baudCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            baudCombo.Items.AddRange(new object[] { "9600", "19200", "38400", "57600", "115200", "230400", "460800", "921600" });
            dataBitsCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            dataBitsCombo.Items.AddRange(new object[] { "5", "6", "7", "8" });
            dataBitsCombo.SelectedItem = "8";
            parityCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            parityCombo.Items.AddRange(new object[] { "None", "Odd", "Even", "Mark", "Space" });
            parityCombo.SelectedItem = "None";
            stopBitsCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            stopBitsCombo.Items.AddRange(new object[] { "1", "1.5", "2" });
            stopBitsCombo.SelectedItem = "1";
            tcpRoleCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            tcpRoleCombo.Items.AddRange(new object[] { "Client", "Server" });
            tcpRoleCombo.SelectedIndex = 0;
            tcpRoleCombo.SelectedIndexChanged += delegate { UpdateCurrentModeFromConnectionTab(); UpdateConnectionFields(); };
            StyleInput(modeCombo);
            StyleInput(tcpRoleCombo);
            StyleInput(portCombo);
            StyleInput(baudCombo);
            StyleInput(dataBitsCombo);
            StyleInput(parityCombo);
            StyleInput(stopBitsCombo);
            StyleInput(hostText);
            bleDeviceCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            bleServiceCombo.DropDownStyle = ComboBoxStyle.DropDown;
            bleCharacteristicCombo.DropDownStyle = ComboBoxStyle.DropDown;
            bleDeviceCombo.SelectedIndexChanged += delegate { LoadSelectedBleDeviceServices(); };
            bleServiceCombo.SelectedIndexChanged += delegate { LoadSelectedBleServiceCharacteristics(); };
            StyleInput(bleDeviceCombo);
            StyleInput(bleServiceCombo);
            StyleInput(bleCharacteristicCombo);
            canBitrateCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            canBitrateCombo.Items.AddRange(new object[] { "10K", "20K", "50K", "100K", "125K", "250K", "500K", "800K", "1000K" });
            canBitrateCombo.SelectedItem = "500K";
            canChannelNumber.Minimum = 0;
            canChannelNumber.Maximum = 15;
            canChannelNumber.Value = 0;
            canIdText.Text = "123";
            canExtendedCheck.Text = "Ext";
            canExtendedCheck.ForeColor = TextMain;
            canExtendedCheck.FlatStyle = FlatStyle.Flat;
            StyleInput(canChannelNumber);
            StyleInput(canBitrateCombo);
            StyleInput(canIdText);
            StyleInput(portNumber);
            StyleInput(localPortNumber);

            hostText.Text = "127.0.0.1";
            scanBleButton.Text = "Scan";
            StyleButton(scanBleButton, false);
            scanBleButton.Click += delegate { ScanBleDevices(); };
            portNumber.Minimum = 1;
            portNumber.Maximum = 65535;
            portNumber.Value = 5000;
            localPortNumber.Minimum = 1;
            localPortNumber.Maximum = 65535;
            localPortNumber.Value = 5001;

            refreshPortsButton.Text = "Refresh";
            StyleButton(refreshPortsButton, false);
            refreshPortsButton.Click += delegate { RefreshSerialPorts(); };
            connectButton.Text = "Connect";
            StyleButton(connectButton, true);
            connectButton.Click += delegate { ToggleConnection(); };

            logCheck.Text = "Log";
            logCheck.ForeColor = TextMain;
            logCheck.FlatStyle = FlatStyle.Flat;
            logCheck.CheckedChanged += delegate
            {
                if (logCheck.Checked)
                    OpenLog();
                else
                    CloseLog();
            };
            logPathText.ReadOnly = true;
            StyleInput(logPathText);

            layout.Controls.Add(tabs, 0, 0);
            layout.Controls.Add(connectionGrid, 0, 1);
            layout.Controls.Add(logoPicture, 1, 0);
            layout.SetRowSpan(logoPicture, 2);
            SelectConnectionTab(0);

            return CreateSection("Connection", "Select a transport and connect.", layout);
        }

        private void PopulateConnectionFields()
        {
            connectionGrid.Controls.Clear();
            if (selectedConnectionTab == 0)
            {
                AddLabel(connectionGrid, "Port", 0, 0);
                AddControl(connectionGrid, portCombo, 1, 0, 2);
                AddControl(connectionGrid, refreshPortsButton, 3, 0, 1);
                AddLabel(connectionGrid, "Baud", 4, 0);
                AddControl(connectionGrid, baudCombo, 5, 0, 2);
                AddLabel(connectionGrid, "Data", 7, 0);
                AddControl(connectionGrid, dataBitsCombo, 8, 0, 1);
                AddLabel(connectionGrid, "Parity", 9, 0);
                AddControl(connectionGrid, parityCombo, 10, 0, 1);
                AddLabel(connectionGrid, "Stop", 11, 0);
                AddControl(connectionGrid, stopBitsCombo, 12, 0, 1);
                AddControl(connectionGrid, logCheck, 13, 0, 1);
                AddControl(connectionGrid, connectButton, 14, 0, 2);
            }
            else if (selectedConnectionTab == 1)
            {
                AddLabel(connectionGrid, "Role", 0, 0);
                AddControl(connectionGrid, tcpRoleCombo, 1, 0, 2);
                AddLabel(connectionGrid, "Host", 3, 0);
                AddControl(connectionGrid, hostText, 4, 0, 4);
                AddLabel(connectionGrid, "Remote", 8, 0);
                AddControl(connectionGrid, portNumber, 9, 0, 2);
                AddControl(connectionGrid, connectButton, 13, 0, 2);
                AddLabel(connectionGrid, "Local", 0, 1);
                AddControl(connectionGrid, localPortNumber, 1, 1, 2);
                AddControl(connectionGrid, logCheck, 3, 1, 1);
            }
            else
            if (selectedConnectionTab == 2)
            {
                AddLabel(connectionGrid, "Host", 0, 0);
                AddControl(connectionGrid, hostText, 1, 0, 4);
                AddLabel(connectionGrid, "Remote", 5, 0);
                AddControl(connectionGrid, portNumber, 6, 0, 2);
                AddLabel(connectionGrid, "Local", 8, 0);
                AddControl(connectionGrid, localPortNumber, 9, 0, 2);
                AddControl(connectionGrid, connectButton, 13, 0, 2);
                AddControl(connectionGrid, logCheck, 0, 1, 1);
            }
            else if (selectedConnectionTab == 3)
            {
                AddLabel(connectionGrid, "Device", 0, 0);
                AddControl(connectionGrid, bleDeviceCombo, 1, 0, 2);
                AddControl(connectionGrid, scanBleButton, 3, 0, 1);
                AddLabel(connectionGrid, "Service", 4, 0);
                AddControl(connectionGrid, bleServiceCombo, 5, 0, 3);
                AddLabel(connectionGrid, "Char", 8, 0);
                AddControl(connectionGrid, bleCharacteristicCombo, 9, 0, 3);
                AddControl(connectionGrid, connectButton, 13, 0, 2);
                AddControl(connectionGrid, logCheck, 0, 1, 1);
            }
            else if (selectedConnectionTab == 4)
            {
                AddLabel(connectionGrid, "Service", 0, 0);
                AddControl(connectionGrid, bleServiceCombo, 1, 0, 5);
                AddLabel(connectionGrid, "Char", 5, 0);
                AddControl(connectionGrid, bleCharacteristicCombo, 6, 0, 5);
                AddControl(connectionGrid, connectButton, 13, 0, 2);
                AddControl(connectionGrid, logCheck, 0, 1, 1);
            }
            else
            {
                AddLabel(connectionGrid, "Channel", 0, 0);
                AddControl(connectionGrid, canChannelNumber, 1, 0, 2);
                AddLabel(connectionGrid, "Bitrate", 3, 0);
                AddControl(connectionGrid, canBitrateCombo, 4, 0, 2);
                AddLabel(connectionGrid, "ID", 6, 0);
                AddControl(connectionGrid, canIdText, 7, 0, 2);
                AddControl(connectionGrid, canExtendedCheck, 9, 0, 1);
                AddControl(connectionGrid, logCheck, 10, 0, 1);
                AddControl(connectionGrid, connectButton, 13, 0, 2);
            }
        }

        private Control BuildMonitorPanel()
        {
            var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 2, Padding = new Padding(0), BackColor = PanelBack };
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 28));
            layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));

            var toolbar = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.LeftToRight, BackColor = PanelBack, WrapContents = false };
            receiveViewCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            receiveViewCombo.Items.AddRange(new object[] { "ASCII", "HEX", "ASCII + HEX" });
            receiveViewCombo.SelectedIndex = 2;
            StyleInput(receiveViewCombo);
            clearButton.Text = "Clear";
            StyleButton(clearButton, false);
            clearButton.Width = 54;
            clearButton.Height = 24;
            clearButton.Margin = new Padding(4, 1, 0, 2);
            clearButton.Click += delegate { ClearMonitor(); };
            txIndicator.Size = new Size(44, 22);
            txIndicator.Margin = new Padding(10, 2, 0, 2);
            rxIndicator.Size = new Size(44, 22);
            rxIndicator.Margin = new Padding(4, 2, 0, 2);
            txActivityTimer.Tick += delegate
            {
                txActivityTimer.Stop();
                txIndicator.Active = false;
            };
            rxActivityTimer.Tick += delegate
            {
                rxActivityTimer.Stop();
                rxIndicator.Active = false;
            };
            toolbar.Controls.Add(new Label { Text = "View", AutoSize = true, TextAlign = ContentAlignment.MiddleLeft, Padding = new Padding(0, 5, 6, 0), ForeColor = TextMuted });
            toolbar.Controls.Add(receiveViewCombo);
            toolbar.Controls.Add(clearButton);
            toolbar.Controls.Add(txIndicator);
            toolbar.Controls.Add(rxIndicator);

            monitorText.Dock = DockStyle.Fill;
            monitorText.ReadOnly = true;
            monitorText.Font = new Font("Consolas", 9F);
            monitorText.BorderStyle = BorderStyle.None;
            monitorText.BackColor = Color.FromArgb(10, 14, 20);
            monitorText.ForeColor = Color.FromArgb(221, 230, 238);

            layout.Controls.Add(toolbar, 0, 0);
            layout.Controls.Add(monitorText, 0, 1);
            return CreateSection("Live Monitor", "Timestamped RX/TX stream.", layout);
        }

        private Control BuildSendPanel()
        {
            var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 12, RowCount = 1, Padding = new Padding(0, 2, 0, 0), BackColor = PanelBack };
            for (var i = 0; i < 12; i++)
                layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f / 12f));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 30));

            sendFormatCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            sendFormatCombo.Items.AddRange(new object[] { "ASCII", "HEX" });
            sendFormatCombo.SelectedIndex = 0;
            StyleInput(sendFormatCombo);
            sendButton.Text = "Send";
            StyleButton(sendButton, true);
            sendButton.Click += delegate { SendManual(); };
            sendText.Multiline = false;
            sendText.ScrollBars = ScrollBars.None;
            sendText.AcceptsReturn = false;
            sendText.Font = new Font("Consolas", 9F);
            sendText.KeyDown += delegate(object sender, KeyEventArgs e)
            {
                if (e.KeyCode == Keys.Enter)
                {
                    e.SuppressKeyPress = true;
                    SendManual();
                }
            };
            StyleInput(sendText);

            AddLabel(layout, "Format", 0, 0);
            AddControl(layout, sendFormatCombo, 1, 0, 2);
            AddControl(layout, sendText, 3, 0, 7);
            AddControl(layout, sendButton, 10, 0, 2);
            return CreateSection("Manual Send", "Type ASCII or HEX payloads.", layout);
        }

        private Control BuildShortcutPanel()
        {
            var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 2, Padding = new Padding(0, 2, 0, 0), BackColor = PanelBack };
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 30));
            layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));

            var toolbar = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.LeftToRight, WrapContents = false, BackColor = PanelBack };
            for (var page = 0; page < ShortcutGroupCount; page++)
            {
                var pageIndex = page;
                var tabButton = new Button { Text = GetShortcutTabName(page), Width = 86, Height = 24, Margin = new Padding(0, 1, 4, 2) };
                StyleShortcutTabButton(tabButton, page == selectedShortcutTab);
                tabButton.Click += delegate { SelectShortcutTab(pageIndex); };
                tabButton.MouseUp += delegate(object sender, MouseEventArgs e)
                {
                    if (e.Button == MouseButtons.Right)
                    {
                        SelectShortcutTab(pageIndex);
                        RenameCurrentShortcutTab();
                    }
                };
                shortcutTabButtons[page] = tabButton;
                toolbar.Controls.Add(tabButton);
            }

            shortcutPageHost.Dock = DockStyle.Fill;
            shortcutPageHost.BackColor = PanelBack;

            for (var page = 0; page < ShortcutGroupCount; page++)
            {
                var grid = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 5, RowCount = 2, BackColor = PanelBack, Padding = new Padding(0, 2, 0, 0) };
                for (var c = 0; c < 5; c++)
                    grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 20));
                for (var r = 0; r < 2; r++)
                    grid.RowStyles.Add(new RowStyle(SizeType.Percent, 50));

                for (var offset = 0; offset < ShortcutsPerGroup; offset++)
                {
                    var index = page * ShortcutsPerGroup + offset;
                    var button = new Button { Dock = DockStyle.Fill, Margin = new Padding(4, 2, 4, 2), Text = "S" + (index + 1).ToString(CultureInfo.InvariantCulture) };
                    StyleShortcutButton(button);
                    button.Click += delegate { SendShortcut(index); };
                    button.MouseUp += delegate(object sender, MouseEventArgs e)
                    {
                        if (e.Button == MouseButtons.Right)
                            EditShortcut(index);
                    };
                    shortcutButtons[index] = button;
                    grid.Controls.Add(button, offset % 5, offset / 5);
                }

                shortcutPages[page] = grid;
                shortcutPageHost.Controls.Add(grid);
            }

            layout.Controls.Add(toolbar, 0, 0);
            layout.Controls.Add(shortcutPageHost, 0, 1);
            SelectShortcutTab(0);
            return CreateSection("Shortcut Buttons", "Right-click a slot to edit.", layout);
        }

        private static void AddLabel(TableLayoutPanel layout, string text, int col, int row)
        {
            layout.Controls.Add(new Label
            {
                Text = text,
                Dock = DockStyle.Fill,
                TextAlign = ContentAlignment.MiddleLeft,
                ForeColor = TextMuted,
                Font = new Font("Segoe UI", 8F, FontStyle.Bold),
                Padding = new Padding(0, 0, 4, 0)
            }, col, row);
        }

        private static void AddControl(TableLayoutPanel layout, Control control, int col, int row, int span)
        {
            control.Dock = DockStyle.Fill;
            control.Margin = new Padding(4, 3, 4, 3);
            layout.Controls.Add(control, col, row);
            layout.SetColumnSpan(control, span);
        }

        private static Control CreateSection(string title, string subtitle, Control content)
        {
            var shell = new RoundedPanel
            {
                Dock = DockStyle.Fill,
                BackColor = PanelBack,
                BorderColor = PanelBorder,
                CornerRadius = 8,
                Padding = new Padding(10, 7, 10, 8),
                Margin = new Padding(0, 0, 0, 8)
            };

            var layout = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 1,
                RowCount = 2,
                BackColor = PanelBack
            };
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 28));
            layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));

            var header = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 1,
                RowCount = 2,
                BackColor = PanelBack,
                Margin = new Padding(0)
            };
            header.RowStyles.Add(new RowStyle(SizeType.Absolute, 24));
            header.RowStyles.Add(new RowStyle(SizeType.Absolute, 0));
            header.Controls.Add(new Label
            {
                Text = title,
                Dock = DockStyle.Fill,
                ForeColor = TextMain,
                Font = new Font("Segoe UI", 10F, FontStyle.Bold),
                TextAlign = ContentAlignment.MiddleLeft
            }, 0, 0);
            header.Controls.Add(new Label
            {
                Text = string.Empty,
                Dock = DockStyle.Fill,
                ForeColor = TextMuted,
                Font = new Font("Segoe UI", 8.5F),
                TextAlign = ContentAlignment.MiddleLeft
            }, 0, 1);

            content.Margin = new Padding(0);
            layout.Controls.Add(header, 0, 0);
            layout.Controls.Add(content, 0, 1);
            shell.Controls.Add(layout);
            return shell;
        }

        private static void StyleInput(Control control)
        {
            control.BackColor = FieldBack;
            control.ForeColor = TextMain;
            control.Font = new Font("Segoe UI", 8.5F);

            var textBox = control as TextBoxBase;
            if (textBox != null)
                textBox.BorderStyle = BorderStyle.FixedSingle;

            var comboBox = control as ComboBox;
            if (comboBox != null)
            {
                comboBox.FlatStyle = FlatStyle.Flat;
                comboBox.Height = 24;
            }

            var numeric = control as NumericUpDown;
            if (numeric != null)
            {
                numeric.BorderStyle = BorderStyle.FixedSingle;
                numeric.TextAlign = HorizontalAlignment.Right;
            }
        }

        internal static void StyleDialogInput(Control control)
        {
            StyleInput(control);
        }

        private static void StyleButton(Button button, bool primary)
        {
            button.FlatStyle = FlatStyle.Flat;
            button.FlatAppearance.BorderSize = 0;
            button.BackColor = primary ? Accent : ButtonBack;
            button.ForeColor = primary ? Color.FromArgb(5, 22, 20) : TextMain;
            button.Font = new Font("Segoe UI", 8.5F, FontStyle.Bold);
            button.Cursor = Cursors.Hand;
            button.UseVisualStyleBackColor = false;
            button.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(57, 220, 184) : ButtonHover;
            button.FlatAppearance.MouseDownBackColor = primary ? AccentDark : Color.FromArgb(29, 36, 46);
        }

        private static void StyleTitleButton(Button button, bool close)
        {
            button.Dock = DockStyle.Fill;
            button.FlatStyle = FlatStyle.Flat;
            button.FlatAppearance.BorderSize = 0;
            button.BackColor = Color.FromArgb(11, 15, 21);
            button.ForeColor = close ? Color.FromArgb(255, 178, 178) : TextMuted;
            button.Font = new Font("Segoe UI", 9F, FontStyle.Bold);
            button.Cursor = Cursors.Hand;
            button.UseVisualStyleBackColor = false;
            button.FlatAppearance.MouseOverBackColor = close ? Color.FromArgb(157, 54, 67) : Color.FromArgb(32, 40, 50);
            button.FlatAppearance.MouseDownBackColor = close ? Color.FromArgb(120, 39, 50) : Color.FromArgb(24, 30, 38);
        }

        internal static void StyleDialogButton(Button button, bool primary)
        {
            StyleButton(button, primary);
        }

        private static void StyleShortcutButton(Button button)
        {
            StyleButton(button, false);
            button.BackColor = Color.FromArgb(29, 37, 47);
            button.FlatAppearance.BorderSize = 1;
            button.FlatAppearance.BorderColor = Color.FromArgb(53, 66, 80);
            button.TextAlign = ContentAlignment.MiddleLeft;
            button.Padding = new Padding(10, 0, 6, 0);
            button.Font = new Font("Segoe UI", 8.5F, FontStyle.Bold);
        }

        private static void StyleShortcutTabButton(Button button, bool selected)
        {
            StyleButton(button, selected);
            button.BackColor = selected ? Accent : Color.FromArgb(30, 38, 49);
            button.ForeColor = selected ? Color.FromArgb(5, 22, 20) : TextMain;
            button.FlatAppearance.BorderSize = 1;
            button.FlatAppearance.BorderColor = selected ? Accent : Color.FromArgb(53, 66, 80);
        }

        private void SelectShortcutTab(int index)
        {
            selectedShortcutTab = index;
            for (var i = 0; i < shortcutPages.Length; i++)
            {
                if (shortcutPages[i] != null)
                    shortcutPages[i].Visible = i == index;
                if (shortcutTabButtons[i] != null)
                    StyleShortcutTabButton(shortcutTabButtons[i], i == index);
            }
            if (shortcutPages[index] != null)
                shortcutPages[index].BringToFront();
        }

        private void SelectConnectionTab(int index)
        {
            if (transport != null)
                return;

            selectedConnectionTab = index;
            for (var i = 0; i < connectionTabButtons.Length; i++)
                if (connectionTabButtons[i] != null)
                    StyleShortcutTabButton(connectionTabButtons[i], i == index);

            PopulateConnectionFields();
            UpdateCurrentModeFromConnectionTab();
            UpdateConnectionFields();
        }

        private void UpdateCurrentModeFromConnectionTab()
        {
            if (selectedConnectionTab == 0)
                currentMode = "Serial";
            else if (selectedConnectionTab == 1)
                currentMode = Convert.ToString(tcpRoleCombo.SelectedItem) == "Server" ? "TCP Server" : "TCP Client";
            else if (selectedConnectionTab == 2)
                currentMode = "UDP";
            else if (selectedConnectionTab == 3)
                currentMode = "GATT Client";
            else if (selectedConnectionTab == 4)
                currentMode = "GATT Server";
            else
                currentMode = "CAN";
        }

        private string GetShortcutTabName(int index)
        {
            EnsureShortcutTabNames();
            return settings.ShortcutTabNames[index];
        }

        private void EnsureShortcutTabNames()
        {
            if (settings.ShortcutTabNames == null)
                settings.ShortcutTabNames = new List<string>();
            while (settings.ShortcutTabNames.Count < ShortcutGroupCount)
                settings.ShortcutTabNames.Add("Group " + (settings.ShortcutTabNames.Count + 1).ToString(CultureInfo.InvariantCulture));
        }

        private void RenameCurrentShortcutTab()
        {
            EnsureShortcutTabNames();
            var index = selectedShortcutTab;
            using (var dialog = new TextEditForm("Rename Shortcut Tab", "Tab Name", settings.ShortcutTabNames[index]))
            {
                if (dialog.ShowDialog(this) == DialogResult.OK)
                {
                    var name = string.IsNullOrWhiteSpace(dialog.Value) ? "Group " + (index + 1).ToString(CultureInfo.InvariantCulture) : dialog.Value.Trim();
                    settings.ShortcutTabNames[index] = name;
                    shortcutTabButtons[index].Text = name;
                    settings.Save();
                }
            }
        }

        private void LoadSettingsToUi()
        {
            EnsureShortcutTabNames();
            var savedMode = string.IsNullOrWhiteSpace(settings.Mode) ? "Serial" : settings.Mode;
            tcpRoleCombo.SelectedItem = savedMode == "TCP Server" ? "Server" : "Client";
            if (tcpRoleCombo.SelectedIndex < 0)
                tcpRoleCombo.SelectedIndex = 0;

            baudCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.BaudRate) ? "115200" : settings.BaudRate;
            if (baudCombo.SelectedIndex < 0)
                baudCombo.SelectedIndex = 4;
            dataBitsCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.SerialDataBits) ? "8" : settings.SerialDataBits;
            if (dataBitsCombo.SelectedIndex < 0)
                dataBitsCombo.SelectedItem = "8";
            parityCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.SerialParity) ? "None" : settings.SerialParity;
            if (parityCombo.SelectedIndex < 0)
                parityCombo.SelectedItem = "None";
            stopBitsCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.SerialStopBits) ? "1" : settings.SerialStopBits;
            if (stopBitsCombo.SelectedIndex < 0)
                stopBitsCombo.SelectedItem = "1";

            hostText.Text = string.IsNullOrWhiteSpace(settings.Host) ? "127.0.0.1" : settings.Host;
            RestoreBleComboText(bleDeviceCombo, settings.BluetoothDevice);
            RestoreBleComboText(bleServiceCombo, settings.BluetoothServiceUuid);
            RestoreBleComboText(bleCharacteristicCombo, settings.BluetoothCharacteristicUuid);
            SetNumericValue(portNumber, settings.RemotePort <= 0 ? 5000 : settings.RemotePort);
            SetNumericValue(localPortNumber, settings.LocalPort <= 0 ? 5001 : settings.LocalPort);
            SetNumericValue(canChannelNumber, settings.CanChannel < 0 ? 0 : settings.CanChannel);
            canBitrateCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.CanBitrate) ? "500K" : settings.CanBitrate;
            if (canBitrateCombo.SelectedIndex < 0)
                canBitrateCombo.SelectedItem = "500K";
            canIdText.Text = string.IsNullOrWhiteSpace(settings.CanIdentifier) ? "123" : settings.CanIdentifier;
            canExtendedCheck.Checked = settings.CanExtended;
            sendFormatCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.SendFormat) ? "ASCII" : settings.SendFormat;
            receiveViewCombo.SelectedItem = string.IsNullOrWhiteSpace(settings.ReceiveView) ? "ASCII + HEX" : settings.ReceiveView;

            if (settings.Shortcuts == null)
                settings.Shortcuts = new List<ShortcutSetting>();
            while (settings.Shortcuts.Count < ShortcutGroupCount * ShortcutsPerGroup)
                settings.Shortcuts.Add(new ShortcutSetting { Name = "S" + (settings.Shortcuts.Count + 1).ToString(CultureInfo.InvariantCulture), Format = "ASCII", Data = string.Empty });

            for (var i = 0; i < shortcutButtons.Length; i++)
                ApplyShortcutText(i);

            for (var i = 0; i < shortcutTabButtons.Length && i < settings.ShortcutTabNames.Count; i++)
                if (shortcutTabButtons[i] != null)
                    shortcutTabButtons[i].Text = settings.ShortcutTabNames[i];

            SelectConnectionTab(savedMode == "CAN" ? 5 : savedMode == "GATT Client" ? 3 : savedMode == "GATT Server" ? 4 : savedMode == "UDP" ? 2 : savedMode.StartsWith("TCP", StringComparison.OrdinalIgnoreCase) ? 1 : 0);
        }

        private void SaveSettingsFromUi()
        {
            UpdateCurrentModeFromConnectionTab();
            settings.Mode = currentMode;
            settings.BaudRate = Convert.ToString(baudCombo.SelectedItem);
            settings.SerialDataBits = Convert.ToString(dataBitsCombo.SelectedItem);
            settings.SerialParity = Convert.ToString(parityCombo.SelectedItem);
            settings.SerialStopBits = Convert.ToString(stopBitsCombo.SelectedItem);
            settings.Host = hostText.Text;
            settings.BluetoothDevice = GetBleComboValue(bleDeviceCombo);
            settings.BluetoothServiceUuid = GetBleComboValue(bleServiceCombo);
            settings.BluetoothCharacteristicUuid = GetBleComboValue(bleCharacteristicCombo);
            settings.RemotePort = (int)portNumber.Value;
            settings.LocalPort = (int)localPortNumber.Value;
            settings.CanChannel = (int)canChannelNumber.Value;
            settings.CanBitrate = Convert.ToString(canBitrateCombo.SelectedItem);
            settings.CanIdentifier = canIdText.Text;
            settings.CanExtended = canExtendedCheck.Checked;
            settings.SendFormat = Convert.ToString(sendFormatCombo.SelectedItem);
            settings.ReceiveView = Convert.ToString(receiveViewCombo.SelectedItem);
            EnsureShortcutTabNames();
            settings.Save();
        }

        private static void SetNumericValue(NumericUpDown number, int value)
        {
            number.Value = Math.Min(number.Maximum, Math.Max(number.Minimum, value));
        }

        private static void RestoreBleComboText(ComboBox combo, string value)
        {
            combo.Items.Clear();
            if (!string.IsNullOrWhiteSpace(value))
            {
                Guid uuid;
                if (Guid.TryParse(value, out uuid))
                    combo.Items.Add(new BleGattItem(value, uuid));
                else
                    combo.Items.Add(value);
                combo.SelectedIndex = 0;
            }
        }

        private static string GetBleComboValue(ComboBox combo)
        {
            var device = combo.SelectedItem as BleDeviceItem;
            if (device != null)
                return device.Id;
            var gatt = combo.SelectedItem as BleGattItem;
            if (gatt != null)
                return gatt.Uuid.ToString();
            return combo.Text;
        }

        private static Guid GetSelectedGattUuid(ComboBox combo, string fieldName)
        {
            var item = combo.SelectedItem as BleGattItem;
            if (item != null)
                return item.Uuid;

            Guid uuid;
            if (Guid.TryParse(combo.Text, out uuid))
                return uuid;

            throw new InvalidOperationException(fieldName + " UUID is invalid.");
        }

        private async void ScanBleDevices()
        {
            try
            {
                scanBleButton.Enabled = false;
                SetStatus("Scanning BLE devices...");
                bleDeviceCombo.Items.Clear();
                bleServiceCombo.Items.Clear();
                bleCharacteristicCombo.Items.Clear();

                var selector = BluetoothLEDevice.GetDeviceSelector();
                var devices = await DeviceInformation.FindAllAsync(selector).AsTask();
                foreach (var device in devices.OrderBy(d => d.Name))
                {
                    var name = string.IsNullOrWhiteSpace(device.Name) ? "(Unnamed BLE device)" : device.Name;
                    bleDeviceCombo.Items.Add(new BleDeviceItem(name, device.Id));
                }

                if (bleDeviceCombo.Items.Count > 0)
                    bleDeviceCombo.SelectedIndex = 0;
                SetStatus("BLE scan complete: " + bleDeviceCombo.Items.Count.ToString(CultureInfo.InvariantCulture) + " device(s)");
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, ex.Message, "BLE Scan Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
            finally
            {
                scanBleButton.Enabled = transport == null && currentMode == "GATT Client";
            }
        }

        private async void LoadSelectedBleDeviceServices()
        {
            var item = bleDeviceCombo.SelectedItem as BleDeviceItem;
            if (item == null)
                return;

            try
            {
                SetStatus("Loading GATT services...");
                bleServiceCombo.Items.Clear();
                bleCharacteristicCombo.Items.Clear();
                using (var device = await BluetoothLEDevice.FromIdAsync(item.Id).AsTask())
                {
                    if (device == null)
                        throw new InvalidOperationException("Unable to open BLE device.");

                    var result = await device.GetGattServicesAsync(BluetoothCacheMode.Uncached).AsTask();
                    if (result.Status != GattCommunicationStatus.Success)
                        throw new InvalidOperationException("Unable to enumerate GATT services: " + result.Status);

                    foreach (var service in result.Services.OrderBy(s => s.Uuid.ToString()))
                        bleServiceCombo.Items.Add(new BleGattItem(GetKnownGattName(service.Uuid, "Service"), service.Uuid));
                }

                if (bleServiceCombo.Items.Count > 0)
                    bleServiceCombo.SelectedIndex = 0;
                SetStatus("GATT services loaded: " + bleServiceCombo.Items.Count.ToString(CultureInfo.InvariantCulture));
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, ex.Message, "BLE Service Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private async void LoadSelectedBleServiceCharacteristics()
        {
            var deviceItem = bleDeviceCombo.SelectedItem as BleDeviceItem;
            var serviceItem = bleServiceCombo.SelectedItem as BleGattItem;
            if (deviceItem == null || serviceItem == null || selectedConnectionTab != 3)
                return;

            try
            {
                SetStatus("Loading GATT characteristics...");
                bleCharacteristicCombo.Items.Clear();
                using (var device = await BluetoothLEDevice.FromIdAsync(deviceItem.Id).AsTask())
                {
                    if (device == null)
                        throw new InvalidOperationException("Unable to open BLE device.");

                    var serviceResult = await device.GetGattServicesForUuidAsync(serviceItem.Uuid, BluetoothCacheMode.Uncached).AsTask();
                    if (serviceResult.Status != GattCommunicationStatus.Success || serviceResult.Services.Count == 0)
                        throw new InvalidOperationException("Unable to open selected GATT service.");

                    using (var service = serviceResult.Services[0])
                    {
                        var charResult = await service.GetCharacteristicsAsync(BluetoothCacheMode.Uncached).AsTask();
                        if (charResult.Status != GattCommunicationStatus.Success)
                            throw new InvalidOperationException("Unable to enumerate characteristics: " + charResult.Status);

                        foreach (var characteristic in charResult.Characteristics.OrderBy(c => c.Uuid.ToString()))
                            bleCharacteristicCombo.Items.Add(new BleGattItem(GetKnownGattName(characteristic.Uuid, "Char"), characteristic.Uuid));
                    }
                }

                if (bleCharacteristicCombo.Items.Count > 0)
                    bleCharacteristicCombo.SelectedIndex = 0;
                SetStatus("GATT characteristics loaded: " + bleCharacteristicCombo.Items.Count.ToString(CultureInfo.InvariantCulture));
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, ex.Message, "BLE Characteristic Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private static string GetKnownGattName(Guid uuid, string fallback)
        {
            return fallback + " " + uuid;
        }

        private void RefreshSerialPorts()
        {
            var selected = Convert.ToString(portCombo.SelectedItem);
            portCombo.Items.Clear();
            portCombo.Items.AddRange(SerialPort.GetPortNames().OrderBy(p => p).Cast<object>().ToArray());
            if (!string.IsNullOrWhiteSpace(settings.SerialPort) && portCombo.Items.Contains(settings.SerialPort))
                portCombo.SelectedItem = settings.SerialPort;
            else if (!string.IsNullOrWhiteSpace(selected) && portCombo.Items.Contains(selected))
                portCombo.SelectedItem = selected;
            else if (portCombo.Items.Count > 0)
                portCombo.SelectedIndex = 0;
        }

        private void UpdateConnectionFields()
        {
            UpdateCurrentModeFromConnectionTab();
            var serial = currentMode == "Serial";
            var tcpClient = currentMode == "TCP Client";
            var tcpServer = currentMode == "TCP Server";
            var udp = currentMode == "UDP";
            var gattClient = currentMode == "GATT Client";
            var gattServer = currentMode == "GATT Server";
            var can = currentMode == "CAN";

            foreach (var button in connectionTabButtons)
                if (button != null)
                    button.Enabled = transport == null;
            tcpRoleCombo.Enabled = selectedConnectionTab == 1 && transport == null;
            portCombo.Enabled = serial && transport == null;
            baudCombo.Enabled = serial && transport == null;
            dataBitsCombo.Enabled = serial && transport == null;
            parityCombo.Enabled = serial && transport == null;
            stopBitsCombo.Enabled = serial && transport == null;
            refreshPortsButton.Enabled = serial && transport == null;
            hostText.Enabled = (tcpClient || udp) && transport == null;
            portNumber.Enabled = (tcpClient || udp) && transport == null;
            localPortNumber.Enabled = (tcpServer || udp) && transport == null;
            scanBleButton.Enabled = gattClient && transport == null;
            bleDeviceCombo.Enabled = gattClient && transport == null;
            bleServiceCombo.Enabled = (gattClient || gattServer) && transport == null;
            bleCharacteristicCombo.Enabled = (gattClient || gattServer) && transport == null;
            canChannelNumber.Enabled = can && transport == null;
            canBitrateCombo.Enabled = can && transport == null;
            canIdText.Enabled = can && transport == null;
            canExtendedCheck.Enabled = can && transport == null;
        }

        private void ToggleConnection()
        {
            if (transport != null)
            {
                CloseTransport();
                return;
            }

            try
            {
                SaveSettingsFromUi();
                settings.SerialPort = Convert.ToString(portCombo.SelectedItem);
                transport = CreateTransport();
                transport.DataReceived += OnDataReceived;
                transport.StatusChanged += message => BeginInvokeSafe(delegate { SetStatus(message); });
                transport.Open();
                connectButton.Text = "Disconnect";
                connectButton.BackColor = Color.FromArgb(238, 104, 104);
                connectButton.ForeColor = Color.White;
                connectButton.FlatAppearance.MouseOverBackColor = Color.FromArgb(255, 126, 126);
                connectButton.FlatAppearance.MouseDownBackColor = Color.FromArgb(191, 72, 72);
                UpdateConnectionFields();
                SetStatus("Connected: " + currentMode);
                AppendMonitor("OPEN", null);
            }
            catch (Exception ex)
            {
                CloseTransport();
                MessageBox.Show(this, ex.Message, "Connection Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private ITransport CreateTransport()
        {
            if (currentMode == "Serial")
            {
                var portName = Convert.ToString(portCombo.SelectedItem);
                if (string.IsNullOrWhiteSpace(portName))
                    throw new InvalidOperationException("Select a serial port.");
                var baudRate = int.Parse(Convert.ToString(baudCombo.SelectedItem), CultureInfo.InvariantCulture);
                var dataBits = int.Parse(Convert.ToString(dataBitsCombo.SelectedItem), CultureInfo.InvariantCulture);
                var parity = ParseSerialParity(Convert.ToString(parityCombo.SelectedItem));
                var stopBits = ParseSerialStopBits(Convert.ToString(stopBitsCombo.SelectedItem));
                return new SerialTransport(portName, baudRate, dataBits, parity, stopBits);
            }

            if (currentMode == "TCP Client")
                return new TcpClientTransport(hostText.Text.Trim(), (int)portNumber.Value);

            if (currentMode == "TCP Server")
                return new TcpServerTransport((int)localPortNumber.Value);

            if (currentMode == "UDP")
                return new UdpTransport((int)localPortNumber.Value, hostText.Text.Trim(), (int)portNumber.Value);

            if (currentMode == "GATT Client")
            {
                var device = bleDeviceCombo.SelectedItem as BleDeviceItem;
                if (device == null)
                    throw new InvalidOperationException("Scan and select a BLE device, service, and characteristic first.");
                return new BluetoothGattClientTransport(device.Id, GetSelectedGattUuid(bleServiceCombo, "Service"), GetSelectedGattUuid(bleCharacteristicCombo, "Characteristic"));
            }

            if (currentMode == "GATT Server")
            {
                return new BluetoothGattServerTransport(GetSelectedGattUuid(bleServiceCombo, "Service"), GetSelectedGattUuid(bleCharacteristicCombo, "Characteristic"));
            }

            if (currentMode == "CAN")
            {
                return new IxxatCanTransport(
                    (byte)canChannelNumber.Value,
                    Convert.ToString(canBitrateCombo.SelectedItem),
                    ParseCanIdentifier(canIdText.Text, canExtendedCheck.Checked),
                    canExtendedCheck.Checked);
            }

            throw new InvalidOperationException("Unsupported mode.");
        }

        private static uint ParseCanIdentifier(string text, bool extended)
        {
            var valueText = (text ?? string.Empty).Trim();
            if (valueText.StartsWith("0x", StringComparison.OrdinalIgnoreCase))
                valueText = valueText.Substring(2);
            if (string.IsNullOrWhiteSpace(valueText))
                throw new InvalidOperationException("Enter a CAN ID.");

            uint id;
            if (!uint.TryParse(valueText, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out id))
                throw new InvalidOperationException("CAN ID must be hexadecimal.");

            var max = extended ? 0x1FFFFFFFu : 0x7FFu;
            if (id > max)
                throw new InvalidOperationException("CAN ID is out of range for " + (extended ? "extended" : "standard") + " frame.");
            return id;
        }

        private static Parity ParseSerialParity(string value)
        {
            Parity parity;
            return Enum.TryParse(value, true, out parity) ? parity : Parity.None;
        }

        private static StopBits ParseSerialStopBits(string value)
        {
            if (string.Equals(value, "1.5", StringComparison.OrdinalIgnoreCase))
                return StopBits.OnePointFive;
            if (string.Equals(value, "2", StringComparison.OrdinalIgnoreCase))
                return StopBits.Two;
            return StopBits.One;
        }

        private void CloseTransport()
        {
            FlushReceivedData();
            if (transport != null)
            {
                transport.DataReceived -= OnDataReceived;
                transport.Close();
                transport.Dispose();
                transport = null;
            }

            connectButton.Text = "Connect";
            StyleButton(connectButton, true);
            UpdateConnectionFields();
            SetStatus("Disconnected");
            AppendMonitor("CLOSE", null);
        }

        private void SendManual()
        {
            SendData(sendText.Text, Convert.ToString(sendFormatCombo.SelectedItem), "TX");
        }

        private void SendShortcut(int index)
        {
            if (index < 0 || index >= settings.Shortcuts.Count)
                return;

            var shortcut = settings.Shortcuts[index];
            if (string.IsNullOrEmpty(shortcut.Data))
            {
                EditShortcut(index);
                return;
            }

            SendData(shortcut.Data, shortcut.Format, "TX S" + (index + 1).ToString(CultureInfo.InvariantCulture));
        }

        private void SendData(string text, string format, string direction)
        {
            if (transport == null)
            {
                MessageBox.Show(this, "Connect first.", "Not Connected", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }

            try
            {
                if (string.Equals(format, "HEX", StringComparison.OrdinalIgnoreCase))
                    DataCodec.ValidateHex(text);

                var bytes = DataCodec.Parse(text, format);
                if (bytes.Length == 0)
                    return;
                transport.Send(bytes);
                AppendMonitor(direction, bytes);
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, ex.Message, "Send Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void OnDataReceived(byte[] bytes)
        {
            BeginInvokeSafe(delegate { QueueReceivedData(bytes); });
        }

        private void QueueReceivedData(byte[] bytes)
        {
            if (bytes == null || bytes.Length == 0)
                return;

            pendingReceiveBytes.AddRange(bytes);
            if (!receiveFlushTimer.Enabled)
                receiveFlushTimer.Start();
        }

        private void FlushReceivedData()
        {
            receiveFlushTimer.Stop();
            if (pendingReceiveBytes.Count == 0)
                return;

            var bytes = pendingReceiveBytes.ToArray();
            pendingReceiveBytes.Clear();
            AppendMonitor("RX", bytes);
        }

        private void AppendMonitor(string direction, byte[] bytes)
        {
            var timestamp = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff", CultureInfo.InvariantCulture);
            var view = Convert.ToString(receiveViewCombo.SelectedItem) ?? "ASCII + HEX";
            var hasBody = bytes != null && bytes.Length > 0;
            var body = string.Empty;
            if (hasBody)
            {
                if (view == "ASCII")
                    body = DataCodec.ToAscii(bytes);
                else if (view == "HEX")
                    body = DataCodec.ToHex(bytes);
                else
                    body = "ASCII: " + DataCodec.ToAscii(bytes) + "    HEX: " + DataCodec.ToHex(bytes);
            }

            var line = "[" + timestamp + "] [" + direction + "]" + (hasBody ? " " + body : string.Empty) + Environment.NewLine;
            FlashActivity(direction);
            monitorText.SelectionStart = monitorText.TextLength;
            if (direction.StartsWith("RX", StringComparison.OrdinalIgnoreCase))
                monitorText.SelectionColor = Color.FromArgb(238, 104, 104);
            else if (direction.StartsWith("TX", StringComparison.OrdinalIgnoreCase))
                monitorText.SelectionColor = Accent;
            else
                monitorText.SelectionColor = TextMuted;
            monitorText.AppendText(line);
            monitorText.SelectionColor = monitorText.ForeColor;
            monitorText.SelectionStart = monitorText.TextLength;
            monitorText.ScrollToCaret();
            WriteLog("[" + timestamp + "] [" + currentMode + "] [" + direction + "]" + (hasBody ? " " + body : string.Empty));
        }

        private void FlashActivity(string direction)
        {
            if (direction.StartsWith("TX", StringComparison.OrdinalIgnoreCase))
            {
                txIndicator.Active = true;
                txActivityTimer.Stop();
                txActivityTimer.Start();
            }
            else if (direction.StartsWith("RX", StringComparison.OrdinalIgnoreCase))
            {
                rxIndicator.Active = true;
                rxActivityTimer.Stop();
                rxActivityTimer.Start();
            }
        }

        private void OpenLog()
        {
            try
            {
                Directory.CreateDirectory(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "logs"));
                var file = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "logs", DateTime.Now.ToString("yyyyMMdd_HHmmss", CultureInfo.InvariantCulture) + ".log");
                logWriter = new StreamWriter(file, true, Encoding.UTF8) { AutoFlush = true };
                logPathText.Text = file;
            }
            catch (Exception ex)
            {
                logCheck.Checked = false;
                MessageBox.Show(this, ex.Message, "Log Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void CloseLog()
        {
            if (logWriter != null)
            {
                logWriter.Dispose();
                logWriter = null;
            }
        }

        private void WriteLog(string line)
        {
            if (logWriter != null)
                logWriter.WriteLine(line);
        }

        private void ClearMonitor()
        {
            monitorText.Clear();
        }

        private void EditShortcut(int index)
        {
            var shortcut = settings.Shortcuts[index];
            using (var dialog = new ShortcutEditForm(shortcut, index + 1, CopyShortcutToManualSend))
            {
                if (dialog.ShowDialog(this) == DialogResult.OK)
                {
                    settings.Shortcuts[index] = dialog.Shortcut;
                    settings.Save();
                    ApplyShortcutText(index);
                }
            }
        }

        private void CopyShortcutToManualSend(string data, string format)
        {
            sendText.Text = data ?? string.Empty;
            if (!string.IsNullOrWhiteSpace(format) && sendFormatCombo.Items.Contains(format))
                sendFormatCombo.SelectedItem = format;
            sendText.SelectionStart = sendText.TextLength;
        }

        private void ApplyShortcutText(int index)
        {
            if (shortcutButtons[index] == null)
                return;

            var shortcut = settings.Shortcuts[index];
            var name = string.IsNullOrWhiteSpace(shortcut.Name) ? "S" + (index + 1).ToString(CultureInfo.InvariantCulture) : shortcut.Name;
            var hasData = !string.IsNullOrWhiteSpace(shortcut.Data);
            shortcutButtons[index].Text = name + "    " + (hasData ? shortcut.Format : "EMPTY");
            shortcutButtons[index].ForeColor = hasData ? TextMain : TextMuted;
            shortcutButtons[index].FlatAppearance.BorderColor = hasData ? Color.FromArgb(58, 82, 93) : Color.FromArgb(43, 52, 64);
            shortcutButtons[index].Tag = shortcut.Data;
        }

        private void SetStatus(string message)
        {
            statusLabel.Text = DateTime.Now.ToString("HH:mm:ss", CultureInfo.InvariantCulture) + "  " + message;
        }

        private void BeginInvokeSafe(Action action)
        {
            if (IsDisposed)
                return;

            if (InvokeRequired)
                BeginInvoke(action);
            else
                action();
        }

        private void TitleBarMouseDown(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
            {
                ReleaseCapture();
                SendMessage(Handle, WM_NCLBUTTONDOWN, (IntPtr)HTCAPTION, IntPtr.Zero);
            }
        }

        protected override void WndProc(ref Message m)
        {
            const int grip = 8;
            if (m.Msg == WM_NCHITTEST && WindowState == FormWindowState.Normal)
            {
                base.WndProc(ref m);
                if ((int)m.Result == HTCLIENT)
                {
                    var point = PointToClient(new Point(m.LParam.ToInt32() & 0xffff, m.LParam.ToInt32() >> 16));
                    var left = point.X <= grip;
                    var right = point.X >= ClientSize.Width - grip;
                    var top = point.Y <= grip;
                    var bottom = point.Y >= ClientSize.Height - grip;

                    if (left && top) m.Result = (IntPtr)HTTOPLEFT;
                    else if (right && top) m.Result = (IntPtr)HTTOPRIGHT;
                    else if (left && bottom) m.Result = (IntPtr)HTBOTTOMLEFT;
                    else if (right && bottom) m.Result = (IntPtr)HTBOTTOMRIGHT;
                    else if (left) m.Result = (IntPtr)HTLEFT;
                    else if (right) m.Result = (IntPtr)HTRIGHT;
                    else if (top) m.Result = (IntPtr)HTTOP;
                    else if (bottom) m.Result = (IntPtr)HTBOTTOM;
                }
                return;
            }

            base.WndProc(ref m);
        }

        private const int WM_NCLBUTTONDOWN = 0x00A1;
        private const int WM_NCHITTEST = 0x0084;
        private const int HTCLIENT = 1;
        private const int HTCAPTION = 2;
        private const int HTLEFT = 10;
        private const int HTRIGHT = 11;
        private const int HTTOP = 12;
        private const int HTTOPLEFT = 13;
        private const int HTTOPRIGHT = 14;
        private const int HTBOTTOM = 15;
        private const int HTBOTTOMLEFT = 16;
        private const int HTBOTTOMRIGHT = 17;

        [DllImport("user32.dll")]
        private static extern bool ReleaseCapture();

        [DllImport("user32.dll")]
        private static extern IntPtr SendMessage(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam);
    }

    internal sealed class RoundedPanel : Panel
    {
        public Color BorderColor { get; set; }
        public int CornerRadius { get; set; }

        public RoundedPanel()
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw | ControlStyles.UserPaint, true);
            BorderColor = Color.FromArgb(47, 57, 70);
            CornerRadius = 12;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;

            var rect = ClientRectangle;
            rect.Width -= 1;
            rect.Height -= 1;

            using (var path = CreateRoundRectanglePath(rect, CornerRadius))
            using (var brush = new SolidBrush(BackColor))
            using (var pen = new Pen(BorderColor))
            {
                e.Graphics.FillPath(brush, path);
                e.Graphics.DrawPath(pen, path);
            }
        }

        protected override void OnResize(EventArgs eventargs)
        {
            base.OnResize(eventargs);
            Region = new Region(CreateRoundRectanglePath(ClientRectangle, CornerRadius));
        }

        public static GraphicsPath CreateRoundRectanglePath(Rectangle bounds, int radius)
        {
            var diameter = radius * 2;
            var path = new GraphicsPath();
            if (diameter <= 0)
            {
                path.AddRectangle(bounds);
                path.CloseFigure();
                return path;
            }

            var arc = new Rectangle(bounds.Location, new Size(diameter, diameter));
            path.AddArc(arc, 180, 90);
            arc.X = bounds.Right - diameter;
            path.AddArc(arc, 270, 90);
            arc.Y = bounds.Bottom - diameter;
            path.AddArc(arc, 0, 90);
            arc.X = bounds.Left;
            path.AddArc(arc, 90, 90);
            path.CloseFigure();
            return path;
        }
    }

    internal sealed class ActivityIndicator : Control
    {
        private bool active;

        public string Label { get; set; }
        public Color ActiveColor { get; set; }

        public bool Active
        {
            get { return active; }
            set
            {
                if (active == value)
                    return;
                active = value;
                Invalidate();
            }
        }

        public ActivityIndicator()
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw | ControlStyles.UserPaint, true);
            BackColor = Color.FromArgb(24, 30, 38);
            ForeColor = Color.FromArgb(147, 159, 174);
            Font = new Font("Segoe UI", 7.8F, FontStyle.Bold);
            Label = string.Empty;
            ActiveColor = Color.FromArgb(35, 197, 160);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;

            var color = Active ? ActiveColor : Color.FromArgb(76, 88, 102);
            var back = Active ? Color.FromArgb(31, 39, 49) : Color.FromArgb(21, 27, 35);
            var border = Active ? ActiveColor : Color.FromArgb(45, 56, 68);
            var rect = ClientRectangle;
            rect.Width -= 1;
            rect.Height -= 1;

            using (var path = RoundedPanel.CreateRoundRectanglePath(rect, Math.Min(Height / 2, 10)))
            using (var backBrush = new SolidBrush(back))
            using (var borderPen = new Pen(border))
            {
                e.Graphics.FillPath(backBrush, path);
                e.Graphics.DrawPath(borderPen, path);
            }

            var dotRect = new Rectangle(7, (Height - 7) / 2, 7, 7);
            using (var dotBrush = new SolidBrush(color))
                e.Graphics.FillEllipse(dotBrush, dotRect);

            using (var textBrush = new SolidBrush(Active ? Color.FromArgb(236, 242, 248) : ForeColor))
            using (var format = new StringFormat { Alignment = StringAlignment.Near, LineAlignment = StringAlignment.Center })
                e.Graphics.DrawString(Label, Font, textBrush, new RectangleF(18, 0, Width - 20, Height), format);
        }
    }

    internal interface ITransport : IDisposable
    {
        event Action<byte[]> DataReceived;
        event Action<string> StatusChanged;
        void Open();
        void Close();
        void Send(byte[] bytes);
    }

    internal sealed class BleDeviceItem
    {
        public string Name { get; }
        public string Id { get; }

        public BleDeviceItem(string name, string id)
        {
            Name = name;
            Id = id;
        }

        public override string ToString()
        {
            return Name;
        }
    }

    internal sealed class BleGattItem
    {
        public string Name { get; }
        public Guid Uuid { get; }

        public BleGattItem(string name, Guid uuid)
        {
            Name = name;
            Uuid = uuid;
        }

        public override string ToString()
        {
            return Name;
        }
    }

    internal sealed class SerialTransport : ITransport
    {
        private readonly SerialPort port;
        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public SerialTransport(string portName, int baudRate, int dataBits, Parity parity, StopBits stopBits)
        {
            port = new SerialPort(portName, baudRate, parity, dataBits, stopBits)
            {
                Encoding = Encoding.ASCII,
                ReadTimeout = 500,
                WriteTimeout = 500
            };
            port.DataReceived += OnDataReceived;
        }

        public void Open()
        {
            port.Open();
            StatusChanged?.Invoke("Serial opened: " + port.PortName);
        }

        public void Send(byte[] bytes)
        {
            port.Write(bytes, 0, bytes.Length);
        }

        public void Close()
        {
            if (port.IsOpen)
                port.Close();
        }

        public void Dispose()
        {
            Close();
            port.Dispose();
        }

        private void OnDataReceived(object sender, SerialDataReceivedEventArgs e)
        {
            var count = port.BytesToRead;
            if (count <= 0)
                return;

            var bytes = new byte[count];
            port.Read(bytes, 0, bytes.Length);
            DataReceived?.Invoke(bytes);
        }
    }

    internal sealed class TcpClientTransport : ITransport
    {
        private readonly string host;
        private readonly int port;
        private TcpClient client;
        private CancellationTokenSource cts;

        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public TcpClientTransport(string host, int port)
        {
            this.host = host;
            this.port = port;
        }

        public void Open()
        {
            cts = new CancellationTokenSource();
            client = new TcpClient();
            client.Connect(host, port);
            StatusChanged?.Invoke("TCP client connected: " + host + ":" + port.ToString(CultureInfo.InvariantCulture));
            Task.Run(() => ReadLoop(client, cts.Token));
        }

        public void Send(byte[] bytes)
        {
            if (client == null || !client.Connected)
                throw new InvalidOperationException("TCP client is not connected.");
            client.GetStream().Write(bytes, 0, bytes.Length);
        }

        public void Close()
        {
            cts?.Cancel();
            client?.Close();
        }

        public void Dispose()
        {
            Close();
            cts?.Dispose();
        }

        private void ReadLoop(TcpClient tcpClient, CancellationToken token)
        {
            var buffer = new byte[8192];
            try
            {
                var stream = tcpClient.GetStream();
                while (!token.IsCancellationRequested)
                {
                    var count = stream.Read(buffer, 0, buffer.Length);
                    if (count <= 0)
                        break;
                    var bytes = new byte[count];
                    System.Buffer.BlockCopy(buffer, 0, bytes, 0, count);
                    DataReceived?.Invoke(bytes);
                }
            }
            catch (Exception ex)
            {
                if (!token.IsCancellationRequested)
                    StatusChanged?.Invoke("TCP receive stopped: " + ex.Message);
            }
        }
    }

    internal sealed class TcpServerTransport : ITransport
    {
        private readonly int localPort;
        private TcpListener listener;
        private TcpClient client;
        private CancellationTokenSource cts;
        private readonly object sync = new object();

        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public TcpServerTransport(int localPort)
        {
            this.localPort = localPort;
        }

        public void Open()
        {
            cts = new CancellationTokenSource();
            listener = new TcpListener(IPAddress.Any, localPort);
            listener.Start();
            StatusChanged?.Invoke("TCP server listening: " + localPort.ToString(CultureInfo.InvariantCulture));
            Task.Run(() => AcceptLoop(cts.Token));
        }

        public void Send(byte[] bytes)
        {
            lock (sync)
            {
                if (client == null || !client.Connected)
                    throw new InvalidOperationException("No TCP client is connected.");
                client.GetStream().Write(bytes, 0, bytes.Length);
            }
        }

        public void Close()
        {
            cts?.Cancel();
            listener?.Stop();
            lock (sync)
            {
                client?.Close();
                client = null;
            }
        }

        public void Dispose()
        {
            Close();
            cts?.Dispose();
        }

        private void AcceptLoop(CancellationToken token)
        {
            while (!token.IsCancellationRequested)
            {
                try
                {
                    var accepted = listener.AcceptTcpClient();
                    lock (sync)
                    {
                        client?.Close();
                        client = accepted;
                    }

                    StatusChanged?.Invoke("TCP client accepted: " + accepted.Client.RemoteEndPoint);
                    ReadClient(accepted, token);
                }
                catch (Exception ex)
                {
                    if (!token.IsCancellationRequested)
                        StatusChanged?.Invoke("TCP accept stopped: " + ex.Message);
                }
            }
        }

        private void ReadClient(TcpClient tcpClient, CancellationToken token)
        {
            var buffer = new byte[8192];
            try
            {
                var stream = tcpClient.GetStream();
                while (!token.IsCancellationRequested)
                {
                    var count = stream.Read(buffer, 0, buffer.Length);
                    if (count <= 0)
                        break;
                    var bytes = new byte[count];
                    System.Buffer.BlockCopy(buffer, 0, bytes, 0, count);
                    DataReceived?.Invoke(bytes);
                }
            }
            catch (Exception ex)
            {
                if (!token.IsCancellationRequested)
                    StatusChanged?.Invoke("TCP client disconnected: " + ex.Message);
            }
        }
    }

    internal sealed class UdpTransport : ITransport
    {
        private readonly int localPort;
        private readonly string remoteHost;
        private readonly int remotePort;
        private UdpClient udp;
        private IPEndPoint remoteEndPoint;
        private CancellationTokenSource cts;

        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public UdpTransport(int localPort, string remoteHost, int remotePort)
        {
            this.localPort = localPort;
            this.remoteHost = remoteHost;
            this.remotePort = remotePort;
        }

        public void Open()
        {
            cts = new CancellationTokenSource();
            udp = new UdpClient(localPort);
            var address = Dns.GetHostAddresses(remoteHost).FirstOrDefault(a => a.AddressFamily == AddressFamily.InterNetwork) ?? Dns.GetHostAddresses(remoteHost).First();
            remoteEndPoint = new IPEndPoint(address, remotePort);
            StatusChanged?.Invoke("UDP opened: local " + localPort.ToString(CultureInfo.InvariantCulture) + ", remote " + remoteEndPoint);
            Task.Run(() => ReceiveLoop(cts.Token));
        }

        public void Send(byte[] bytes)
        {
            if (udp == null)
                throw new InvalidOperationException("UDP is not open.");
            udp.Send(bytes, bytes.Length, remoteEndPoint);
        }

        public void Close()
        {
            cts?.Cancel();
            udp?.Close();
        }

        public void Dispose()
        {
            Close();
            cts?.Dispose();
        }

        private void ReceiveLoop(CancellationToken token)
        {
            while (!token.IsCancellationRequested)
            {
                try
                {
                    var sender = new IPEndPoint(IPAddress.Any, 0);
                    var bytes = udp.Receive(ref sender);
                    remoteEndPoint = sender;
                    DataReceived?.Invoke(bytes);
                    StatusChanged?.Invoke("UDP received from: " + sender);
                }
                catch (Exception ex)
                {
                    if (!token.IsCancellationRequested)
                        StatusChanged?.Invoke("UDP receive stopped: " + ex.Message);
                }
            }
        }
    }

    internal sealed class IxxatCanTransport : ITransport
    {
        private readonly byte channelIndex;
        private readonly string bitrateName;
        private readonly uint transmitId;
        private readonly bool extendedFrame;
        private readonly AutoResetEvent receiveEvent = new AutoResetEvent(false);
        private IVciDeviceManager deviceManager;
        private IVciDeviceList deviceList;
        private IVciDevice device;
        private IBalObject bal;
        private ICanControl control;
        private ICanChannel channel;
        private ICanMessageReader reader;
        private ICanMessageWriter writer;
        private Thread receiveThread;
        private volatile bool running;

        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public IxxatCanTransport(byte channelIndex, string bitrateName, uint transmitId, bool extendedFrame)
        {
            this.channelIndex = channelIndex;
            this.bitrateName = string.IsNullOrWhiteSpace(bitrateName) ? "500K" : bitrateName;
            this.transmitId = transmitId;
            this.extendedFrame = extendedFrame;
        }

        public void Open()
        {
            RunStep("load VCI4 server", delegate
            {
                deviceManager = VciServer.Instance().DeviceManager;
                deviceList = deviceManager.GetDeviceList();
            });
            RunStep("find IXXAT CAN device", delegate
            {
                foreach (IVciDevice candidate in deviceList)
                {
                    device = candidate;
                    break;
                }

                if (device == null)
                    throw new InvalidOperationException("No IXXAT VCI4 CAN device found. Install the HMS/IXXAT VCI4 driver and connect USB-to-CAN V2 compact.");
            });
            RunStep("open bus access layer", delegate { bal = device.OpenBusAccessLayer(); });
            RunStep("open CAN channel " + channelIndex.ToString(CultureInfo.InvariantCulture), delegate
            {
                control = bal.OpenSocket(channelIndex, typeof(ICanControl)) as ICanControl;
                channel = bal.OpenSocket(channelIndex, typeof(ICanChannel)) as ICanChannel;
                if (control == null || channel == null)
                    throw new InvalidOperationException("Selected CAN channel is not available.");
            });
            RunStep("initialize CAN FIFOs", delegate
            {
                channel.Initialize(256, 256, false);
                reader = channel.GetMessageReader();
                writer = channel.GetMessageWriter();
                reader.AssignEvent(receiveEvent);
            });
            RunStep("start CAN line " + bitrateName, delegate
            {
                control.InitLine(CanOperatingModes.Standard | CanOperatingModes.Extended, ResolveBitrate(bitrateName));
                control.StartLine();
                channel.Activate();
            });
            running = true;
            receiveThread = new Thread(ReceiveLoop) { IsBackground = true, Name = "IXXAT CAN RX" };
            receiveThread.Start();
            StatusChanged?.Invoke("CAN opened: " + device.Description + " ch " + channelIndex.ToString(CultureInfo.InvariantCulture) + " " + bitrateName);
        }

        private static void RunStep(string label, Action action)
        {
            try
            {
                action();
            }
            catch (Exception ex)
            {
                if (label == "load VCI4 server" && ContainsFileNotFound(ex))
                    throw new InvalidOperationException("IXXAT CAN VCI4 driver runtime was not found. Install the HMS/IXXAT VCI4 driver package for USB-to-CAN V2, then restart this app.", ex);

                throw new InvalidOperationException("IXXAT CAN " + label + " failed: " + BuildExceptionMessage(ex), ex);
            }
        }

        private static bool ContainsFileNotFound(Exception ex)
        {
            while (ex != null)
            {
                if (ex is FileNotFoundException || ex is DllNotFoundException)
                    return true;
                ex = ex.InnerException;
            }
            return false;
        }

        private static string BuildExceptionMessage(Exception ex)
        {
            var messages = new List<string>();
            while (ex != null)
            {
                if (!string.IsNullOrWhiteSpace(ex.Message))
                    messages.Add(ex.Message);
                ex = ex.InnerException;
            }
            return messages.Count == 0 ? "Unknown error." : string.Join(" / ", messages.Distinct());
        }

        public void Send(byte[] bytes)
        {
            if (writer == null)
                throw new InvalidOperationException("CAN writer is not open.");
            if (bytes == null)
                bytes = new byte[0];
            if (bytes.Length > 8)
                throw new InvalidOperationException("Classic CAN payload must be 0..8 bytes.");

            var message = (ICanMessage)VciServer.Instance().MsgFactory.CreateMsg(typeof(ICanMessage));
            message.Clear();
            message.FrameType = CanMsgFrameType.Data;
            message.Identifier = transmitId;
            message.ExtendedFrameFormat = extendedFrame;
            message.DataLength = (byte)bytes.Length;
            for (var i = 0; i < bytes.Length; i++)
                message[i] = bytes[i];

            if (!writer.SendMessage(message))
                throw new IOException("CAN transmit FIFO is full.");
        }

        public void Close()
        {
            running = false;
            receiveEvent.Set();
            if (receiveThread != null && receiveThread.IsAlive)
                receiveThread.Join(500);

            try { channel?.Deactivate(); } catch { }
            try { control?.StopLine(); } catch { }
            try { control?.ResetLine(); } catch { }
        }

        public void Dispose()
        {
            Close();
            DisposeObject(writer);
            DisposeObject(reader);
            DisposeObject(channel);
            DisposeObject(control);
            DisposeObject(bal);
            DisposeObject(device);
            DisposeObject(deviceList);
            DisposeObject(deviceManager);
            receiveEvent.Dispose();
        }

        private void ReceiveLoop()
        {
            while (running)
            {
                receiveEvent.WaitOne(100);
                if (!running || reader == null)
                    continue;

                try
                {
                    ICanMessage message;
                    while (reader.ReadMessage(out message))
                    {
                        if (message.FrameType != CanMsgFrameType.Data || message.RemoteTransmissionRequest)
                            continue;

                        var length = Math.Min((int)message.DataLength, 8);
                        var bytes = new byte[length];
                        for (var i = 0; i < length; i++)
                            bytes[i] = message[i];
                        DataReceived?.Invoke(bytes);
                    }
                }
                catch (Exception ex)
                {
                    StatusChanged?.Invoke("CAN receive error: " + ex.Message);
                }
            }
        }

        private static CanBitrate ResolveBitrate(string value)
        {
            switch ((value ?? string.Empty).Trim().ToUpperInvariant())
            {
                case "10K": return CanBitrate.Cia10KBit;
                case "20K": return CanBitrate.Cia20KBit;
                case "50K": return CanBitrate.Cia50KBit;
                case "100K": return CanBitrate._100KBit;
                case "125K": return CanBitrate.Cia125KBit;
                case "250K": return CanBitrate.Cia250KBit;
                case "800K": return CanBitrate.Cia800KBit;
                case "1000K": return CanBitrate.Cia1000KBit;
                default: return CanBitrate.Cia500KBit;
            }
        }

        private static void DisposeObject(object value)
        {
            var disposable = value as IDisposable;
            if (disposable != null)
                disposable.Dispose();
        }
    }

    internal sealed class BluetoothGattClientTransport : ITransport
    {
        private readonly string deviceId;
        private readonly Guid serviceUuid;
        private readonly Guid characteristicUuid;
        private BluetoothLEDevice device;
        private GattDeviceService service;
        private GattCharacteristic characteristic;

        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public BluetoothGattClientTransport(string deviceId, Guid serviceUuid, Guid characteristicUuid)
        {
            this.deviceId = deviceId;
            this.serviceUuid = serviceUuid;
            this.characteristicUuid = characteristicUuid;
        }

        public void Open()
        {
            OpenAsync().GetAwaiter().GetResult();
        }

        public void Send(byte[] bytes)
        {
            if (characteristic == null)
                throw new InvalidOperationException("GATT characteristic is not connected.");

            var props = characteristic.CharacteristicProperties;
            var option = props.HasFlag(GattCharacteristicProperties.WriteWithoutResponse)
                ? GattWriteOption.WriteWithoutResponse
                : GattWriteOption.WriteWithResponse;
            var status = characteristic.WriteValueAsync(bytes.AsBuffer(), option).AsTask().GetAwaiter().GetResult();
            if (status != GattCommunicationStatus.Success)
                throw new InvalidOperationException("GATT write failed: " + status);
        }

        public void Close()
        {
            if (characteristic != null)
            {
                characteristic.ValueChanged -= OnValueChanged;
                characteristic = null;
            }
            service?.Dispose();
            service = null;
            device?.Dispose();
            device = null;
        }

        public void Dispose()
        {
            Close();
        }

        private async Task OpenAsync()
        {
            device = await BluetoothLEDevice.FromIdAsync(deviceId).AsTask();
            if (device == null)
                throw new InvalidOperationException("Unable to open BLE device.");

            var serviceResult = await device.GetGattServicesForUuidAsync(serviceUuid, BluetoothCacheMode.Uncached).AsTask();
            if (serviceResult.Status != GattCommunicationStatus.Success || serviceResult.Services.Count == 0)
                throw new InvalidOperationException("Unable to open GATT service: " + serviceResult.Status);

            service = serviceResult.Services[0];
            var charResult = await service.GetCharacteristicsForUuidAsync(characteristicUuid, BluetoothCacheMode.Uncached).AsTask();
            if (charResult.Status != GattCommunicationStatus.Success || charResult.Characteristics.Count == 0)
                throw new InvalidOperationException("Unable to open GATT characteristic: " + charResult.Status);

            characteristic = charResult.Characteristics[0];
            characteristic.ValueChanged += OnValueChanged;
            var props = characteristic.CharacteristicProperties;
            if (props.HasFlag(GattCharacteristicProperties.Notify) || props.HasFlag(GattCharacteristicProperties.Indicate))
            {
                var cccd = props.HasFlag(GattCharacteristicProperties.Notify)
                    ? GattClientCharacteristicConfigurationDescriptorValue.Notify
                    : GattClientCharacteristicConfigurationDescriptorValue.Indicate;
                var status = await characteristic.WriteClientCharacteristicConfigurationDescriptorAsync(cccd).AsTask();
                if (status != GattCommunicationStatus.Success)
                    StatusChanged?.Invoke("GATT notify subscription failed: " + status);
            }

            StatusChanged?.Invoke("GATT client connected: " + device.Name);
        }

        private void OnValueChanged(GattCharacteristic sender, GattValueChangedEventArgs args)
        {
            DataReceived?.Invoke(args.CharacteristicValue.ToArray());
        }
    }

    internal sealed class BluetoothGattServerTransport : ITransport
    {
        private readonly Guid serviceUuid;
        private readonly Guid characteristicUuid;
        private GattServiceProvider provider;
        private GattLocalCharacteristic characteristic;
        private readonly List<GattSubscribedClient> subscribedClients = new List<GattSubscribedClient>();

        public event Action<byte[]> DataReceived;
        public event Action<string> StatusChanged;

        public BluetoothGattServerTransport(Guid serviceUuid, Guid characteristicUuid)
        {
            this.serviceUuid = serviceUuid;
            this.characteristicUuid = characteristicUuid;
        }

        public void Open()
        {
            OpenAsync().GetAwaiter().GetResult();
        }

        public void Send(byte[] bytes)
        {
            if (characteristic == null)
                throw new InvalidOperationException("GATT server is not running.");
            if (subscribedClients.Count == 0)
                throw new InvalidOperationException("No GATT client is subscribed.");

            var writer = new DataWriter();
            writer.WriteBytes(bytes);
            var buffer = writer.DetachBuffer();
            foreach (var client in subscribedClients.ToArray())
                characteristic.NotifyValueAsync(buffer, client).AsTask().GetAwaiter().GetResult();
        }

        public void Close()
        {
            subscribedClients.Clear();
            provider?.StopAdvertising();
            provider = null;
            characteristic = null;
        }

        public void Dispose()
        {
            Close();
        }

        private async Task OpenAsync()
        {
            var result = await GattServiceProvider.CreateAsync(serviceUuid).AsTask();
            if (result.Error != BluetoothError.Success)
                throw new InvalidOperationException("Unable to create GATT service: " + result.Error);

            provider = result.ServiceProvider;
            var parameters = new GattLocalCharacteristicParameters
            {
                CharacteristicProperties = GattCharacteristicProperties.Read | GattCharacteristicProperties.Write | GattCharacteristicProperties.Notify,
                ReadProtectionLevel = GattProtectionLevel.Plain,
                WriteProtectionLevel = GattProtectionLevel.Plain,
                UserDescription = "reblessTerm"
            };

            var charResult = await provider.Service.CreateCharacteristicAsync(characteristicUuid, parameters).AsTask();
            if (charResult.Error != BluetoothError.Success)
                throw new InvalidOperationException("Unable to create GATT characteristic: " + charResult.Error);

            characteristic = charResult.Characteristic;
            characteristic.WriteRequested += OnWriteRequested;
            characteristic.SubscribedClientsChanged += OnSubscribedClientsChanged;
            provider.StartAdvertising(new GattServiceProviderAdvertisingParameters { IsConnectable = true, IsDiscoverable = true });
            StatusChanged?.Invoke("GATT server advertising");
        }

        private async void OnWriteRequested(GattLocalCharacteristic sender, GattWriteRequestedEventArgs args)
        {
            var deferral = args.GetDeferral();
            try
            {
                var request = await args.GetRequestAsync().AsTask();
                if (request != null)
                {
                    DataReceived?.Invoke(request.Value.ToArray());
                    request.Respond();
                }
            }
            finally
            {
                deferral.Complete();
            }
        }

        private void OnSubscribedClientsChanged(GattLocalCharacteristic sender, object args)
        {
            subscribedClients.Clear();
            subscribedClients.AddRange(sender.SubscribedClients);
            StatusChanged?.Invoke("GATT subscribed clients: " + subscribedClients.Count.ToString(CultureInfo.InvariantCulture));
        }
    }

    internal static class DataCodec
    {
        public static byte[] Parse(string text, string format)
        {
            if (string.Equals(format, "HEX", StringComparison.OrdinalIgnoreCase))
                return ParseHex(text);
            return Encoding.ASCII.GetBytes(text ?? string.Empty);
        }

        public static void ValidateHex(string text)
        {
            if (string.IsNullOrWhiteSpace(text))
                return;

            var normalized = NormalizeHexText(text);
            var tokens = SplitHexTokens(normalized);
            if (tokens.Length == 0)
                return;

            if (tokens.Length == 1 && tokens[0].Length > 2)
            {
                var compact = tokens[0];
                if (compact.Length % 2 != 0)
                    throw new FormatException("HEX text must contain an even number of digits.");

                EnsureHexDigits(compact, "HEX text contains invalid digit: ");
                return;
            }

            foreach (var token in tokens)
            {
                if (token.Length > 2)
                    throw new FormatException("HEX byte is too long: " + token);
                EnsureHexDigits(token, "HEX byte contains invalid digit: ");
            }
        }

        public static string ToAscii(byte[] bytes)
        {
            var builder = new StringBuilder(bytes.Length);
            foreach (var b in bytes)
            {
                if (b == 13)
                    builder.Append("\\r");
                else if (b == 10)
                    builder.Append("\\n");
                else if (b >= 32 && b <= 126)
                    builder.Append((char)b);
                else
                    builder.Append('.');
            }
            return builder.ToString();
        }

        public static string ToHex(byte[] bytes)
        {
            return string.Join(" ", bytes.Select(b => b.ToString("X2", CultureInfo.InvariantCulture)));
        }

        private static byte[] ParseHex(string text)
        {
            if (string.IsNullOrWhiteSpace(text))
                return new byte[0];

            ValidateHex(text);

            var normalized = NormalizeHexText(text);
            var tokens = SplitHexTokens(normalized);
            if (tokens.Length == 1 && tokens[0].Length > 2)
            {
                var compact = tokens[0];
                var compactBytes = new List<byte>();
                for (var i = 0; i < compact.Length; i += 2)
                    compactBytes.Add(byte.Parse(compact.Substring(i, 2), NumberStyles.HexNumber, CultureInfo.InvariantCulture));
                return compactBytes.ToArray();
            }

            return tokens.Select(t =>
                byte.Parse(t, NumberStyles.HexNumber, CultureInfo.InvariantCulture)).ToArray();
        }

        private static string NormalizeHexText(string text)
        {
            return (text ?? string.Empty).Replace("0x", string.Empty).Replace("0X", string.Empty);
        }

        private static string[] SplitHexTokens(string text)
        {
            return text.Split(new[] { ' ', '\t', '\r', '\n', ',', '-', ';' }, StringSplitOptions.RemoveEmptyEntries);
        }

        private static void EnsureHexDigits(string text, string messagePrefix)
        {
            foreach (var c in text)
            {
                if (!IsHexDigit(c))
                    throw new FormatException(messagePrefix + c);
            }
        }

        private static bool IsHexDigit(char c)
        {
            return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
        }
    }

    [Serializable]
    public sealed class AppSettings
    {
        public string CompanyName { get; set; }
        public string LogoFileName { get; set; }
        public string Mode { get; set; }
        public string SerialPort { get; set; }
        public string BaudRate { get; set; }
        public string SerialDataBits { get; set; }
        public string SerialParity { get; set; }
        public string SerialStopBits { get; set; }
        public string Host { get; set; }
        public string BluetoothDevice { get; set; }
        public string BluetoothServiceUuid { get; set; }
        public string BluetoothCharacteristicUuid { get; set; }
        public int CanChannel { get; set; }
        public string CanBitrate { get; set; }
        public string CanIdentifier { get; set; }
        public bool CanExtended { get; set; }
        public int RemotePort { get; set; }
        public int LocalPort { get; set; }
        public string SendFormat { get; set; }
        public string ReceiveView { get; set; }
        public List<string> ShortcutTabNames { get; set; } = new List<string>();
        public List<ShortcutSetting> Shortcuts { get; set; } = new List<ShortcutSetting>();

        public static AppSettings Load()
        {
            try
            {
                var path = SettingsPath;
                if (!File.Exists(path))
                    return CreateDefault();
                using (var stream = File.OpenRead(path))
                {
                    var settings = (AppSettings)new XmlSerializer(typeof(AppSettings)).Deserialize(stream);
                    settings.ApplyConfigOverrides();
                    return settings;
                }
            }
            catch
            {
                return CreateDefault();
            }
        }

        public void Save()
        {
            Directory.CreateDirectory(Path.GetDirectoryName(SettingsPath));
            using (var stream = File.Create(SettingsPath))
                new XmlSerializer(typeof(AppSettings)).Serialize(stream, this);
        }

        private static AppSettings CreateDefault()
        {
            var settings = new AppSettings
            {
                CompanyName = GetConfigDefault("CompanyName", "reblessTerm"),
                LogoFileName = GetConfigDefault("LogoFileName", "logo.png"),
                Mode = "Serial",
                BaudRate = "115200",
                SerialDataBits = "8",
                SerialParity = "None",
                SerialStopBits = "1",
                Host = "127.0.0.1",
                BluetoothDevice = "Device ID or BLE address",
                BluetoothServiceUuid = "00000000-0000-0000-0000-000000000000",
                BluetoothCharacteristicUuid = "00000000-0000-0000-0000-000000000000",
                CanChannel = 0,
                CanBitrate = "500K",
                CanIdentifier = "123",
                CanExtended = false,
                RemotePort = 5000,
                LocalPort = 5001,
                SendFormat = "ASCII",
                ReceiveView = "ASCII + HEX"
            };
            for (var group = 1; group <= MainForm.ShortcutGroupCount; group++)
                settings.ShortcutTabNames.Add("Group " + group.ToString(CultureInfo.InvariantCulture));

            for (var i = 1; i <= MainForm.ShortcutGroupCount * MainForm.ShortcutsPerGroup; i++)
                settings.Shortcuts.Add(new ShortcutSetting { Name = "S" + i.ToString(CultureInfo.InvariantCulture), Format = "ASCII", Data = string.Empty });

            return settings;
        }

        private void ApplyConfigOverrides()
        {
            var companyName = GetConfigValue("CompanyName");
            if (!string.IsNullOrWhiteSpace(companyName))
                CompanyName = companyName;

            var logoFileName = GetConfigValue("LogoFileName");
            if (!string.IsNullOrWhiteSpace(logoFileName))
                LogoFileName = logoFileName;
        }

        private static string GetConfigDefault(string key, string fallback)
        {
            var value = GetConfigValue(key);
            return string.IsNullOrWhiteSpace(value) ? fallback : value.Trim();
        }

        private static string GetConfigValue(string key)
        {
            return ConfigurationManager.AppSettings[key];
        }

        private static string SettingsPath
        {
            get
            {
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "reblessTerm", "settings.xml");
            }
        }
    }

    [Serializable]
    public sealed class ShortcutSetting
    {
        public string Name { get; set; }
        public string Format { get; set; }
        public string Data { get; set; }
    }

    internal sealed class TextEditForm : Form
    {
        private readonly TextBox valueText = new TextBox();
        private readonly Button okButton = new Button();
        private readonly Button cancelButton = new Button();

        public string Value { get; private set; }

        public TextEditForm(string title, string label, string value)
        {
            Text = title;
            Value = value ?? string.Empty;
            StartPosition = FormStartPosition.CenterParent;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = false;
            ClientSize = new Size(420, 132);
            Font = new Font("Segoe UI", 9F);
            BackColor = MainForm.AppBackForDialog;
            ForeColor = MainForm.TextMainForDialog;

            var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 3, RowCount = 3, Padding = new Padding(18), BackColor = MainForm.AppBackForDialog };
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 82));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 92));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 36));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 12));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 38));
            Controls.Add(layout);

            valueText.Text = Value;
            MainForm.StyleDialogInput(valueText);
            okButton.Text = "OK";
            cancelButton.Text = "Cancel";
            MainForm.StyleDialogButton(okButton, true);
            MainForm.StyleDialogButton(cancelButton, false);
            okButton.Click += delegate { Value = valueText.Text; DialogResult = DialogResult.OK; Close(); };
            cancelButton.Click += delegate { DialogResult = DialogResult.Cancel; Close(); };
            AcceptButton = okButton;
            CancelButton = cancelButton;
            valueText.KeyDown += delegate(object sender, KeyEventArgs e)
            {
                if (e.KeyCode == Keys.Enter)
                {
                    e.SuppressKeyPress = true;
                    Value = valueText.Text;
                    DialogResult = DialogResult.OK;
                    Close();
                }
                else if (e.KeyCode == Keys.Escape)
                {
                    e.SuppressKeyPress = true;
                    DialogResult = DialogResult.Cancel;
                    Close();
                }
            };

            layout.Controls.Add(new Label { Text = label, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleLeft, ForeColor = MainForm.TextMutedForDialog, Font = new Font("Segoe UI", 8.5F, FontStyle.Bold) }, 0, 0);
            valueText.Dock = DockStyle.Fill;
            valueText.Margin = new Padding(4, 3, 4, 3);
            layout.Controls.Add(valueText, 1, 0);
            layout.SetColumnSpan(valueText, 2);
            okButton.Dock = DockStyle.Fill;
            cancelButton.Dock = DockStyle.Fill;
            okButton.Margin = new Padding(4, 3, 4, 3);
            cancelButton.Margin = new Padding(4, 3, 4, 3);
            layout.Controls.Add(okButton, 1, 2);
            layout.Controls.Add(cancelButton, 2, 2);
        }
    }

    internal sealed class ShortcutEditForm : Form
    {
        private readonly TextBox nameText = new TextBox();
        private readonly ComboBox formatCombo = new ComboBox();
        private readonly TextBox dataText = new TextBox();
        private readonly Button okButton = new Button();
        private readonly Button copyButton = new Button();
        private readonly Button cancelButton = new Button();
        private readonly Action<string, string> copyDataAction;

        public ShortcutSetting Shortcut { get; private set; }

        public ShortcutEditForm(ShortcutSetting shortcut, int number, Action<string, string> copyDataAction)
        {
            this.copyDataAction = copyDataAction;
            Shortcut = new ShortcutSetting
            {
                Name = shortcut.Name,
                Format = string.IsNullOrWhiteSpace(shortcut.Format) ? "ASCII" : shortcut.Format,
                Data = shortcut.Data
            };

            Text = "Edit Shortcut " + number.ToString(CultureInfo.InvariantCulture);
            StartPosition = FormStartPosition.CenterParent;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = false;
            ClientSize = new Size(520, 330);
            Font = new Font("Segoe UI", 9F);
            BackColor = MainForm.AppBackForDialog;
            ForeColor = MainForm.TextMainForDialog;

            BuildUi();
            nameText.Text = Shortcut.Name;
            formatCombo.SelectedItem = Shortcut.Format;
            if (formatCombo.SelectedIndex < 0)
                formatCombo.SelectedIndex = 0;
            dataText.Text = Shortcut.Data;
        }

        private void BuildUi()
        {
            var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 4, RowCount = 5, Padding = new Padding(18), BackColor = MainForm.AppBackForDialog };
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 80));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 90));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 34));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 34));
            layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 8));
            layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 38));
            Controls.Add(layout);

            formatCombo.DropDownStyle = ComboBoxStyle.DropDownList;
            formatCombo.Items.AddRange(new object[] { "ASCII", "HEX" });
            dataText.Multiline = true;
            dataText.ScrollBars = ScrollBars.Vertical;
            dataText.Font = new Font("Consolas", 10F);
            okButton.Text = "OK";
            copyButton.Text = "COPY";
            cancelButton.Text = "Cancel";
            MainForm.StyleDialogInput(nameText);
            MainForm.StyleDialogInput(formatCombo);
            MainForm.StyleDialogInput(dataText);
            MainForm.StyleDialogButton(okButton, true);
            MainForm.StyleDialogButton(copyButton, false);
            MainForm.StyleDialogButton(cancelButton, false);
            okButton.Click += delegate { SaveAndClose(); };
            copyButton.Click += delegate { CopyToManualSend(); };
            cancelButton.Click += delegate { DialogResult = DialogResult.Cancel; Close(); };
            AcceptButton = okButton;
            CancelButton = cancelButton;
            nameText.KeyDown += SaveOnEnter;
            formatCombo.KeyDown += SaveOnEnter;
            dataText.KeyDown += SaveOnEnter;
            nameText.KeyDown += CancelOnEscape;
            formatCombo.KeyDown += CancelOnEscape;
            dataText.KeyDown += CancelOnEscape;

            MainFormAddLabel(layout, "Name", 0, 0);
            MainFormAddControl(layout, nameText, 1, 0, 3);
            MainFormAddLabel(layout, "Format", 0, 1);
            MainFormAddControl(layout, formatCombo, 1, 1, 1);
            MainFormAddLabel(layout, "Data", 0, 2);
            MainFormAddControl(layout, dataText, 1, 2, 3);
            MainFormAddControl(layout, copyButton, 1, 4, 1);
            MainFormAddControl(layout, okButton, 2, 4, 1);
            MainFormAddControl(layout, cancelButton, 3, 4, 1);
        }

        private static void MainFormAddLabel(TableLayoutPanel layout, string text, int col, int row)
        {
            layout.Controls.Add(new Label
            {
                Text = text,
                Dock = DockStyle.Fill,
                TextAlign = ContentAlignment.MiddleLeft,
                ForeColor = MainForm.TextMutedForDialog,
                Font = new Font("Segoe UI", 8.5F, FontStyle.Bold)
            }, col, row);
        }

        private static void MainFormAddControl(TableLayoutPanel layout, Control control, int col, int row, int span)
        {
            control.Dock = DockStyle.Fill;
            control.Margin = new Padding(4, 3, 4, 3);
            layout.Controls.Add(control, col, row);
            layout.SetColumnSpan(control, span);
        }

        private void SaveAndClose()
        {
            try
            {
                DataCodec.Parse(dataText.Text, Convert.ToString(formatCombo.SelectedItem));
                Shortcut = new ShortcutSetting
                {
                    Name = string.IsNullOrWhiteSpace(nameText.Text) ? "Shortcut" : nameText.Text.Trim(),
                    Format = Convert.ToString(formatCombo.SelectedItem),
                    Data = dataText.Text
                };
                DialogResult = DialogResult.OK;
                Close();
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, ex.Message, "Invalid Shortcut Data", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void CopyToManualSend()
        {
            copyDataAction?.Invoke(dataText.Text, Convert.ToString(formatCombo.SelectedItem));
        }

        private void SaveOnEnter(object sender, KeyEventArgs e)
        {
            if (e.KeyCode != Keys.Enter)
                return;

            e.SuppressKeyPress = true;
            SaveAndClose();
        }

        private void CancelOnEscape(object sender, KeyEventArgs e)
        {
            if (e.KeyCode != Keys.Escape)
                return;

            e.SuppressKeyPress = true;
            DialogResult = DialogResult.Cancel;
            Close();
        }
    }
}
