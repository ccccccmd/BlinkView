LangString BV_InstallTitle 1033 "Install BlinkView"
LangString BV_InstallTitle 2052 "安装 BlinkView"

LangString BV_RemoveTitle 1033 "Uninstall BlinkView"
LangString BV_RemoveTitle 2052 "卸载 BlinkView"

LangString BV_UninstallInfo 1033 "Remove BlinkView, its shortcuts and its registration with Windows. Your pictures will stay in place."
LangString BV_UninstallInfo 2052 "将移除 BlinkView 程序、安装时创建的快捷方式和注册信息。保留你的图片。"

LangString BV_Busy 1033 "Another BlinkView setup is running. Try again after it finishes."
LangString BV_Busy 2052 "已有安装或卸载任务正在进行。请稍后重试。"

!if "${ARCH}" == "arm64"
LangString BV_NeedARM64 1033 "This package requires Windows 11 on ARM64."
LangString BV_NeedARM64 2052 "此安装包需要 ARM64 版 Windows 11。"
!else
LangString BV_NeedX64 1033 "This package requires Windows x64."
LangString BV_NeedX64 2052 "此版本需要 x64 版 Windows。"

LangString BV_NeedWindows 1033 "This installer requires Windows 10 or later."
LangString BV_NeedWindows 2052 "请在 Windows 10 或更高版本上运行安装程序。"

!endif

LangString BV_Conflict 1033 "An existing folder or installation uses this location. Check $INSTDIR before you try again."
LangString BV_Conflict 2052 "已有其他目录占用安装位置。请先检查 $INSTDIR，安装程序不会覆盖其中的文件。"

LangString BV_WrongPath 1033 "This folder does not match the recorded installation."
LangString BV_WrongPath 2052 "卸载位置与已有的安装记录不一致。"

LangString BV_BadPath 1033 "Enter a full folder path with a drive letter, such as D:\Apps\BlinkView."
LangString BV_BadPath 2052 "请填写带盘符的完整文件夹路径，例如 D:\Apps\BlinkView。"

LangString BV_LongPath 1033 "Choose a shorter installation path. The limit is 175 characters."
LangString BV_LongPath 2052 "安装路径过长。请将路径缩短至 175 个字符以内。"

LangString BV_BadDrive 1033 "Choose a local drive or a connected USB drive."
LangString BV_BadDrive 2052 "请选择本机磁盘或已连接的移动磁盘。"

LangString BV_Protected 1033 "Choose a separate folder for BlinkView inside this directory."
LangString BV_Protected 2052 "请在该目录下为 BlinkView 单独指定一个子文件夹。"

LangString BV_Inaccessible 1033 "Setup cannot read this location. Check the path and folder permissions."
LangString BV_Inaccessible 2052 "无法读取安装位置。请检查路径和文件夹的访问权限。"

LangString BV_Admin 1033 "Installing or removing BlinkView for all users requires administrator approval."
LangString BV_Admin 2052 "为所有用户安装或卸载 BlinkView 需要管理员批准。"

LangString BV_Move 1033 "To change the installation folder, uninstall the existing copy first."
LangString BV_Move 2052 "如需更换安装目录，请先卸载已安装的版本。"

LangString BV_ViewerOpen 1033 "Close all BlinkView windows and check write access to BlinkView.exe before trying again."
LangString BV_ViewerOpen 2052 "无法更新 BlinkView.exe。请关闭正在使用的 BlinkView 窗口后重试。"

LangString BV_WriteFail 1033 "Setup could not write the files. Check disk space and folder permissions."
LangString BV_WriteFail 2052 "安装文件写入失败。请检查可用空间和安装目录。"

LangString BV_RegFail 1033 "Windows could not register the app. Check your account permissions."
LangString BV_RegFail 2052 "Windows 未能保存全部应用注册信息。请检查当前账户的权限后重试。"

LangString BV_RemoveFail 1033 "Close all BlinkView windows and try again."
LangString BV_RemoveFail 2052 "无法移除 BlinkView.exe，请关闭相关窗口后重试。"

LangString BV_Intro 1033 "Choose who can use BlinkView and where to install it."
LangString BV_Intro 2052 "选择使用范围和安装位置。"

LangString BV_Scope 1033 "Only for &me"
LangString BV_Scope 2052 "仅为当前用户安装(&M)"

LangString BV_Everyone 1033 "&Everyone on this PC (requires an administrator)"
LangString BV_Everyone 2052 "为这台电脑的所有用户安装（需要管理员权限）(&E)"

LangString BV_Browse 1033 "&Browse…"
LangString BV_Browse 2052 "浏览(&B)…"

LangString BV_LaunchFrom 1033 "Launch BlinkView from Start or the Open with menu."
LangString BV_LaunchFrom 2052 "可从开始菜单或图片的“打开方式”启动。"

LangString BV_Location 1033 "Installation folder"
LangString BV_Location 2052 "安装位置"

LangString BV_Desktop 1033 "Create a &desktop shortcut"
LangString BV_Desktop 2052 "创建桌面快捷方式(&D)"

LangString BV_Defaults 1033 "Your default viewer will stay the same. You can change it later in Windows Settings."
LangString BV_Defaults 2052 "保留当前默认看图器。安装后可在 Windows 设置中自行选择默认应用。"

LangString BV_DisclaimerLink 1033 "Developed primarily by AI · Read the disclaimer"
LangString BV_DisclaimerLink 2052 "由 AI 主导开发 · 查看免责声明"

LangString BV_Disclaimer 1033 "BlinkView was developed primarily by AI. It is provided “as is” without warranties of any kind, express or implied. Keep backups of important photos.$\r$\n$\r$\nUnless applicable law requires otherwise or the parties agree otherwise in writing, the authors and contributors are not liable for losses arising from the use of BlinkView or the inability to use it, including file corruption, data loss and work interruptions."
LangString BV_Disclaimer 2052 "BlinkView 由 AI 主导开发，按现状提供，不作任何明示或默示的担保。请妥善备份重要图片。$\r$\n$\r$\n除适用法律另有规定或另有书面约定外，作者和贡献者不对因使用或无法使用 BlinkView 造成的损失承担责任，包括文件损坏、数据丢失和工作中断。"

LangString BV_InstallNow 1033 "&Install"
LangString BV_InstallNow 2052 "安装(&I)"

LangString BV_Finished 1033 "Installation complete"
LangString BV_Finished 2052 "安装完成"

LangString BV_Ready 1033 "BlinkView ${VERSION} is ready"
LangString BV_Ready 2052 "BlinkView ${VERSION} 已准备好"

LangString BV_QuickStart 1033 "Drop an image into the window or press Ctrl + O.$\r$\nPress G for the filmstrip or W to fit the image to the window width."
LangString BV_QuickStart 2052 "把图片拖入窗口，或按 Ctrl + O 打开图片。$\r$\n按 G 展开胶片条，按 W 阅读长图。"

LangString BV_Launch 1033 "Launch &BlinkView"
LangString BV_Launch 2052 "启动 BlinkView(&B)"

LangString BV_Settings 1033 "Open Windows default app &settings"
LangString BV_Settings 2052 "打开 Windows 默认应用设置(&S)"

LangString BV_ChooseTypes 1033 "To use BlinkView by default, choose file types in Windows Settings."
LangString BV_ChooseTypes 2052 "需要默认使用 BlinkView 时，请在设置中选择要关联的图片格式。"

LangString BV_FinishNow 1033 "&Finish"
LangString BV_FinishNow 2052 "完成(&F)"

LangString BV_ImageType 1033 "BlinkView image"
LangString BV_ImageType 2052 "BlinkView 图片"

LangString BV_ContextOpen 1033 "Open with BlinkView"
LangString BV_ContextOpen 2052 "用 BlinkView 打开"

LangString BV_ShellDesc 1033 "View local images, browse a folder and read long screenshots."
LangString BV_ShellDesc 2052 "查看本地图片、浏览同一文件夹，按宽度阅读长图。"
