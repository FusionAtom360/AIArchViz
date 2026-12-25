// SPDX-License-Identifier: MIT
// What R does to video memory and the frame time (T-668). It loads the package,
// reads this process's video memory from DXGI and times frames, presses R
// several times a few seconds apart, and compares.
//
// It needs `-game -RenderOffscreen`, `-ArchVizPackage=<dir>` (R writes nothing
// into it, but give it a copy) and `-ArchVizReloadMemory`. Otherwise it does
// nothing. See `cargo test -p archviz-xtask -- --ignored ue_reload_memory`.

#include "ArchVizInteractionHelpers.h"
#include "ArchVizWaitForWalking.h"

#if WITH_DEV_AUTOMATION_TESTS && PLATFORM_WINDOWS

#include "Engine/GameViewportClient.h"
#include "Engine/StaticMesh.h"
#include "HAL/IConsoleManager.h"
#include "HAL/RunnableThread.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "RHIGlobals.h"
#include "RHIStats.h"
#include "DynamicRHI.h"
#include "RenderTimer.h"
#include "UObject/UObjectIterator.h"

#include "Windows/AllowWindowsPlatformTypes.h"
#include <dxgi1_4.h>
#include "Windows/HideWindowsPlatformTypes.h"

#include <atomic>

namespace
{
	/** The reloads, and how long after each the next one is pressed. */
	constexpr int32 Reloads = 5;
	constexpr double Between = 3;
	/** Before the first measurement, and after the last reload. */
	constexpr double SettleFor = 15;
	constexpr double EndFor = 30;
	/** Over which a frame time is averaged. */
	constexpr double TimeFor = 5;

	/** Over which the frames after the last reload are logged, one line each. */
	constexpr double LogEvery = 2;

	/**
	 * How far from a fresh load the end may be. The textures the engine counts
	 * may differ by 64 MB, far under a second copy of any package's images; all
	 * video memory by 1024 MB, which is what D3D12 was seen to keep of heaps
	 * that two scenes had filled; the frame by a tenth and 1 ms.
	 */
	constexpr double TextureMargin = 64;
	constexpr double MemoryMargin = 1024;
	constexpr double FrameShare = 1.1;
	constexpr double FrameMargin = 1;

	/** This process's video memory on the adapter the engine draws with, in MB. */
	class FVideoMemory
	{
	public:
		FVideoMemory()
		{
			IDXGIFactory1* Factory = nullptr;
			if (FAILED(CreateDXGIFactory1(__uuidof(IDXGIFactory1), reinterpret_cast<void**>(&Factory))))
			{
				return;
			}
			IDXGIAdapter1* Each = nullptr;
			for (UINT I = 0; !Adapter && Factory->EnumAdapters1(I, &Each) == S_OK; ++I)
			{
				DXGI_ADAPTER_DESC1 Desc;
				if (SUCCEEDED(Each->GetDesc1(&Desc)) && GRHIAdapterName == Desc.Description)
				{
					Each->QueryInterface(__uuidof(IDXGIAdapter3), reinterpret_cast<void**>(&Adapter));
				}
				Each->Release();
			}
			Factory->Release();
		}

		~FVideoMemory()
		{
			if (Adapter)
			{
				Adapter->Release();
			}
		}

		bool Valid() const { return Adapter != nullptr; }

		/** On the card, and what Windows holds for it in system memory. */
		void Read(double& Local, double& Shared, double* Budget = nullptr) const
		{
			DXGI_QUERY_VIDEO_MEMORY_INFO Info = {};
			Local = Shared = 0;
			if (Adapter && SUCCEEDED(Adapter->QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &Info)))
			{
				Local = Info.CurrentUsage / 1048576.0;
				if (Budget)
				{
					*Budget = Info.Budget / 1048576.0;
				}
			}
			if (Adapter && SUCCEEDED(Adapter->QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &Info)))
			{
				Shared = Info.CurrentUsage / 1048576.0;
			}
		}

	private:
		IDXGIAdapter3* Adapter = nullptr;
	};

	/** The most video memory in use at any moment, a reload's own among them. */
	class FPeak final : public FRunnable
	{
	public:
		explicit FPeak(const FVideoMemory& InMemory)
			: Memory(InMemory), Thread(FRunnableThread::Create(this, TEXT("ArchVizVideoMemory")))
		{
		}

		virtual ~FPeak() override
		{
			bDone = true;
			if (Thread)
			{
				Thread->WaitForCompletion();
				delete Thread;
			}
		}

		virtual uint32 Run() override
		{
			while (!bDone)
			{
				double Local, Shared;
				Memory.Read(Local, Shared);
				if (Local + Shared > Most)
				{
					Most = Local + Shared;
				}
				FPlatformProcess::Sleep(0.02f);
			}
			return 0;
		}

		std::atomic<double> Most = 0;

	private:
		const FVideoMemory& Memory;
		std::atomic<bool> bDone = false;
		FRunnableThread* Thread = nullptr;
	};

	struct FMeasure
	{
		double Local = 0;
		double Shared = 0;
		double Textures = 0;
		double Frame = 0;
		double Gpu = 0;
	};

	class FMeasureReloads final : public IAutomationLatentCommand
	{
	public:
		FMeasureReloads(FAutomationTestBase& InTest, UWorld& InWorld) : Test(InTest), World(&InWorld) {}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			if (!Pawn || !Memory.Valid())
			{
				Test.AddError(TEXT("no player, or no video memory to read"));
				return true;
			}
			const double Now = FPlatformTime::Seconds();
			// R is done over frames (T-670): the wait is counted from its end.
			if (Pressed > 0)
			{
				// The old scene is drawn meanwhile: how long the worst frame holds it.
				Longest = FMath::Max(Longest, Now - Frame);
				Frame = Now;
				++During;
				if (Pawn->Reloading())
				{
					return false;
				}
				const FString Took = FString::Printf(
					TEXT("T-668 reload %d took %.1f s, %d frames, the longest %.0f ms: %s"), Done, Now - Pressed,
					During, Longest * 1000, *Pawn->GetStatus());
				Test.AddInfo(Took);
				UE_LOG(LogTemp, Display, TEXT("%s"), *Took);
				Test.TestEqual(TEXT("reloaded"), Pawn->GetStatus(), FString(TEXT("reloaded")));
				Pressed = 0;
				Since = Last = Now;
				return false;
			}
			if (Since == 0)
			{
				IConsoleManager::Get().FindConsoleVariable(TEXT("r.VSync"))->Set(0, ECVF_SetByConsole);
				IConsoleManager::Get().FindConsoleVariable(TEXT("t.MaxFPS"))->Set(0, ECVF_SetByConsole);
				Peak = MakeUnique<FPeak>(Memory);
				Since = Now;
				return false;
			}
			if (Done == Reloads)
			{
				LogRecovery(Now);
			}
			// Settle, then time frames.
			const double Settle = Done == 0 ? SettleFor : Done == Reloads ? EndFor : Between;
			if (Now - Since < Settle)
			{
				Last = Now;
				return false;
			}
			Sum += Now - Last;
			GpuSum += FPlatformTime::ToMilliseconds(RHIGetGPUFrameCycles());
			Last = Now;
			++Frames;
			const double Timed = Done == 0 || Done == Reloads ? TimeFor : 1;
			if (Now - Since < Settle + Timed)
			{
				return false;
			}

			FMeasure Measure;
			double Budget = 0;
			Memory.Read(Measure.Local, Measure.Shared, &Budget);
			FTextureMemoryStats Stats;
			RHIGetTextureMemoryStats(Stats);
			Measure.Textures = (Stats.StreamingMemorySize + Stats.NonStreamingMemorySize) / 1048576.0;
			Measure.Frame = Sum / Frames * 1000;
			Measure.Gpu = GpuSum / Frames;
			Report(Measure, Budget);
			if (Done == 0)
			{
				Fresh = Measure;
			}
			if (Done == Reloads)
			{
				Check(Measure);
				Peak.Reset();
				return true;
			}
			++Done;
			Pressed = Frame = FPlatformTime::Seconds();
			During = 0;
			Longest = 0;
			Pawn->ReloadScene();
			Sum = GpuSum = 0;
			Frames = 0;
			return false;
		}

	private:
		/** How the memory and the frames come back after the last reload. */
		void LogRecovery(double Now)
		{
			++Window;
			if (Now - WindowFrom < LogEvery)
			{
				return;
			}
			if (WindowFrom > 0)
			{
				double Local, Shared;
				Memory.Read(Local, Shared);
				UE_LOG(LogTemp, Display, TEXT("T-668 %.0f s after the last reload: %.0f MB, frame %.1f ms"),
					Now - Since, Local, (Now - WindowFrom) / Window * 1000);
			}
			WindowFrom = Now;
			Window = 0;
		}

		void Report(const FMeasure& Measure, double Budget)
		{
			int32 Textures = 0;
			for (TObjectIterator<UTexture2D> It; It; ++It)
			{
				Textures += It->GetOuter() == GetTransientPackage() ? 1 : 0;
			}
			int32 Meshes = 0;
			for (TObjectIterator<UStaticMesh> It; It; ++It)
			{
				Meshes += It->GetOuter() == GetTransientPackage() ? 1 : 0;
			}
			const FString Line = FString::Printf(
				TEXT("T-668 after %d reloads: video memory %.0f MB on the card (budget %.0f MB), %.0f MB shared, ")
				TEXT("peak %.0f MB, textures %.0f MB; frame %.1f ms, GPU %.1f ms; %d textures, %d meshes"),
				Done, Measure.Local, Budget, Measure.Shared, Peak->Most.load(), Measure.Textures, Measure.Frame,
				Measure.Gpu, Textures, Meshes);
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
		}

		void Check(const FMeasure& Measure)
		{
			Test.TestTrue(*FString::Printf(TEXT("textures %.0f MB, fresh %.0f MB"), Measure.Textures, Fresh.Textures),
				Measure.Textures <= Fresh.Textures + TextureMargin);
			Test.TestTrue(*FString::Printf(TEXT("video memory %.0f MB, at most %.0f over the fresh %.0f"),
							  Measure.Local + Measure.Shared, MemoryMargin, Fresh.Local + Fresh.Shared),
				Measure.Local + Measure.Shared <= Fresh.Local + Fresh.Shared + MemoryMargin);
			Test.TestTrue(*FString::Printf(TEXT("frame %.1f ms, fresh %.1f ms"), Measure.Frame, Fresh.Frame),
				Measure.Frame <= Fresh.Frame * FrameShare + FrameMargin);
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FVideoMemory Memory;
		TUniquePtr<FPeak> Peak;
		FMeasure Fresh;
		int32 Done = 0;
		int32 Frames = 0;
		double Since = 0;
		double Pressed = 0;
		double Frame = 0;
		double Longest = 0;
		int32 During = 0;
		double Last = 0;
		double Sum = 0;
		double GpuSum = 0;
		double WindowFrom = 0;
		int32 Window = 0;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadMemoryProbeTest, "ArchViz.ReloadMemoryProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizReloadMemoryProbeTest::RunTest(const FString&)
{
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	// A switch, with or without a value.
	if (!FCString::Strifind(FCommandLine::Get(), TEXT("-ArchVizReloadMemory")) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing a package (see ue_reload_memory)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FMeasureReloads(*this, *World));
	return true;
}

#endif
