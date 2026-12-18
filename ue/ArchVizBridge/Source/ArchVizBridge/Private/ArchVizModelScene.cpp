// SPDX-License-Identifier: MIT
// The parts of scene.json that place model files (T-516): an element's
// `rotation` and a model slot's `models`.

#include "ArchVizLoadCommon.h"

#include "Dom/JsonObject.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace ArchViz
{
	namespace
	{
		bool Fail(FString& Error, const FString& Why)
		{
			Error = Why;
			return false;
		}

		/** Whether a path names a file inside the package folder. */
		bool Inside(const FString& Path)
		{
			return !Path.IsEmpty() && FPaths::IsRelative(Path) && !Path.StartsWith(TEXT("/")) &&
				!Path.StartsWith(TEXT("\\")) && !Path.Contains(TEXT(":")) && !Path.Contains(TEXT(".."));
		}
	}

	bool ParseModelFields(const FString& Json, FScene& Scene, FString& Error)
	{
		TSharedPtr<FJsonObject> Root;
		if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Json), Root) || !Root.IsValid())
		{
			return Fail(Error, TEXT("scene.json is not a JSON object"));
		}
		// ParseScene has checked the lists; they are in the same order.
		const TArray<TSharedPtr<FJsonValue>>* Elements = nullptr;
		if (Root->TryGetArrayField(TEXT("elements"), Elements) && Elements->Num() == Scene.Elements.Num())
		{
			for (int32 I = 0; I < Scene.Elements.Num(); ++I)
			{
				const TSharedPtr<FJsonObject>* Element = nullptr;
				double Turns = 0;
				// null for every GLB that is not a model file.
				if ((*Elements)[I]->TryGetObject(Element) && (*Element)->TryGetNumberField(TEXT("rotation"), Turns))
				{
					if (!(Turns >= 0 && Turns <= 3) || Turns != FMath::FloorToDouble(Turns))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: rotation of '%s' is not 0 to 3 quarter turns"), *Scene.Elements[I].Id));
					}
					Scene.Elements[I].Rotation = static_cast<int32>(Turns);
				}
			}
		}
		const TArray<TSharedPtr<FJsonValue>>* Slots = nullptr;
		if (Root->TryGetArrayField(TEXT("variant_slots"), Slots) && Slots->Num() == Scene.VariantSlots.Num())
		{
			for (const TSharedPtr<FJsonValue>& Value : *Slots)
			{
				const TSharedPtr<FJsonObject>* Slot = nullptr;
				const TSharedPtr<FJsonObject>* Models = nullptr;
				FString Id;
				if (!Value->TryGetObject(Slot) || !(*Slot)->TryGetStringField(TEXT("id"), Id) ||
					!(*Slot)->TryGetObjectField(TEXT("models"), Models))
				{
					continue;
				}
				FVariantSlot* Found = Scene.VariantSlots.FindByPredicate([&](const FVariantSlot& S) { return S.Id == Id; });
				for (const auto& Option : (*Models)->Values)
				{
					FString Path;
					if (!Option.Value->TryGetString(Path) || !Inside(Path))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: a model file of slot '%s' leaves the package"), *Id));
					}
					if (Found)
					{
						Found->Models.Add(FString(Option.Key), Path);
					}
				}
			}
		}
		return true;
	}
}
