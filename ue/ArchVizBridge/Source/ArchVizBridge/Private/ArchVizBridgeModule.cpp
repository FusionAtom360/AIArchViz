// SPDX-License-Identifier: MIT
// Besides the module itself: the loading screen's first state (T-605), shown
// in the window while Unreal starts, before any package is read.

#include "ArchVizLoadingScreen.h"
#include "Modules/ModuleManager.h"
#include "PreLoadScreenBase.h"
#include "PreLoadScreenManager.h"

namespace
{
	class FArchVizStartupScreen final : public FPreLoadScreenBase
	{
	public:
		virtual void Init() override
		{
			Widget = SNew(SArchVizLoading);
			ArchViz::FScreen Screen;
			Screen.State = ArchViz::EScreen::Starting;
			Widget->Show(Screen);
		}

		virtual TSharedPtr<SWidget> GetWidget() override { return Widget; }
		virtual const TSharedPtr<const SWidget> GetWidget() const override { return Widget; }

		virtual void CleanUp() override
		{
			Widget.Reset();
			FPreLoadScreenBase::CleanUp();
		}

	private:
		TSharedPtr<SArchVizLoading> Widget;
	};

	class FArchVizBridgeModule final : public FDefaultModuleImpl
	{
	public:
		virtual void StartupModule() override
		{
			// The editor and its commandlets have their own startup.
			FPreLoadScreenManager* Manager = FPreLoadScreenManager::Get();
			if (GIsEditor || IsRunningDedicatedServer() || IsRunningCommandlet() || !Manager)
			{
				return;
			}
			const TSharedRef<FArchVizStartupScreen> Screen = MakeShared<FArchVizStartupScreen>();
			Screen->Init();
			Manager->RegisterPreLoadScreen(Screen);
		}
	};
}

IMPLEMENT_MODULE(FArchVizBridgeModule, ArchVizBridge);
