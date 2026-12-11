// SPDX-License-Identifier: MIT
// Path A (spec 12.1, Q-121 1): the package GLBs are given to Datasmith
// Runtime as they are. It translates on another thread, then reports a file it
// cannot read in `LoadedScene`. An accepted file would need game ticks to be
// imported, which this loader does not do: it reports that instead, and the
// path would then be built out (Q-121 1 (a)).

#include "ArchVizLoadCommon.h"

#include "DatasmithRuntime.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformTime.h"
#include "Misc/Paths.h"

namespace ArchViz
{
	namespace
	{
		constexpr double VerdictSeconds = 10;

		class FDatasmithLoader final : public ISceneLoader
		{
		public:
			virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) override
			{
				FScene Scene;
				if (!ReadScene(PackageDir, Scene, Error))
				{
					return false;
				}
				const FElement* First = Scene.Elements.FindByPredicate(
					[](const FElement& E) { return !E.Mesh.IsEmpty(); });
				if (!First)
				{
					Error = TEXT("the package has no mesh");
					return false;
				}

				ADatasmithRuntimeActor* Actor = Owner.GetWorld()->SpawnActor<ADatasmithRuntimeActor>();
				const FString File = FPaths::ConvertRelativePathToFull(PackageDir / First->Mesh);
				// The text it holds until the translation says something else.
				const FString Initial = Actor ? Actor->LoadedScene : FString();
				if (!Actor || !Actor->LoadFile(File))
				{
					Error = FString::Printf(TEXT("%s: Datasmith Runtime did not take the file"), *First->Mesh);
					return false;
				}
				const double Start = FPlatformTime::Seconds();
				while ((Actor->LoadedScene.IsEmpty() || Actor->LoadedScene == Initial) &&
FPlatformTime::Seconds() - Start < VerdictSeconds)
				{
					FPlatformProcess::Sleep(0.05f);
				}
				const FString Verdict = Actor->LoadedScene;
				Error = Verdict.Contains(TEXT("not supported"))
					? FString::Printf(TEXT("%s: %s"), *First->Mesh, *Verdict)
					: FString::Printf(TEXT("%s: accepted or no verdict (\"%s\"); importing it is not built"),
						  *First->Mesh, *Verdict);
				return false;
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeDatasmithLoader()
	{
		return MakeUnique<FDatasmithLoader>();
	}
}
